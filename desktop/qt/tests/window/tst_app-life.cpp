// SPDX-License-Identifier: GPL-3.0-or-later
// What happens around the window: when it opens, closes and comes back, and how the app ends.
#include "app-for-tests.h"
#include "app-info.h"
#include "app-life.h"
#include "file-portal.h"
#include "panel-for-tests.h"

#include <QSignalSpy>

#include <fcntl.h>
#include <unistd.h>

using namespace Qt::StringLiterals;
using namespace krtek;
using Contact = service::ServiceState::Contact;

namespace {

// The part of logind that knows about sleep.
class Logind : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.login1.Manager")

public:
    Logind() {
        if (!m_peer.bus.registerObject(u"/org/freedesktop/login1"_s, this,
                                       QDBusConnection::ExportScriptableSlots) ||
            !m_peer.bus.registerService(u"org.freedesktop.login1"_s))
            qFatal("logind can't start");
    }
    ~Logind() override {
        if (m_delay >= 0)
            ::close(m_delay);
    }

    void prepareForSleep(bool isStarting) const {
        auto signal =
            QDBusMessage::createSignal(u"/org/freedesktop/login1"_s,
                                       u"org.freedesktop.login1.Manager"_s, u"PrepareForSleep"_s);
        signal << isStarting;
        m_peer.bus.send(signal);
    }
    // Whether the app still wants the computer to wait before it sleeps.
    bool isDelayed() const {
        char byte = 0;
        return m_delay >= 0 && ::read(m_delay, &byte, 1) < 0;
    }

    QStringList asked;

public slots:
    Q_SCRIPTABLE QDBusUnixFileDescriptor Inhibit(const QString &what, const QString &who,
                                                 const QString &, const QString &mode) {
        asked << what + u' ' + who + u' ' + mode;
        int ends[2];
        if (m_delay >= 0)
            ::close(m_delay);
        if (pipe2(ends, O_CLOEXEC | O_NONBLOCK) != 0)
            qFatal("There is no pipe");
        m_delay = ends[0];
        QDBusUnixFileDescriptor theirs(ends[1]);
        ::close(ends[1]);
        return theirs;
    }

private:
    BusPeer m_peer{u"logind"_s};
    int m_delay = -1;
};

struct LifeForTests {
    explicit LifeForTests(AppForTests::Options options = {}) : app(withoutWindow(options)) {}

    static AppForTests::Options withoutWindow(AppForTests::Options options) {
        options.showWindow = false;
        return options;
    }
    void start() {
        life.start({});
        QVERIFY(QTest::qWaitForWindowActive(&app.window));
        QTRY_VERIFY(app.route() == Route::Main && app.items(u"Page"_s).size() == 1);
    }
    // As the user does with the button of the title bar.
    void closeWindow() {
        QVERIFY(app.window.close());
        QTRY_VERIFY(!app.window.isVisible());
    }

    AppForTests app;
    app::AppLife life{app.session, app.mainWindow, {.systemBus = QDBusConnection::sessionBus()}};
};

} // namespace

class AppLifeTest : public QObject {
    Q_OBJECT

private slots:
    void closingHidesTheWindow() {
        LifeForTests test({.scene = u"connected"_s});
        test.start();
        test.app.click(u"Connection details"_s);
        QTRY_VERIFY(test.app.route() != Route::Main);
        const auto page = test.app.session.navigation.current().id;
        test.closeWindow();
        QTest::qWait(50);
        // Qt would only end the program itself, not a test.
        QVERIFY(!QGuiApplication::quitOnLastWindowClosed());
        QCOMPARE(test.app.timesEnded, 0);
        QCOMPARE(test.app.session.service.contact(), Contact::Connected);

        // It comes back as it was left.
        test.life.showWindow({});
        QVERIFY(QTest::qWaitForWindowActive(&test.app.window));
        QCOMPARE(test.app.session.navigation.current().id, page);
        test.app.press(Qt::Key_Escape);
        QTRY_COMPARE(test.app.route(), Route::Main);
    }

    void comesBackWhenTheFileDialogOfTheDesktopIsDone() {
        const PortalOnBus portal;
        LifeForTests test;
        test.start();
        test.closeWindow();
        test.app.session.fileChooser.open([](app::FileChooser::Outcome, const QString &) {});
        QTRY_VERIFY(test.app.window.isVisible());
    }

    void forgetsThePageWhenHiddenForLong() {
        LifeForTests test({.scene = u"connected"_s, .resetDelay = std::chrono::milliseconds(1)});
        test.start();
        test.app.click(u"Connection details"_s);
        QTRY_VERIFY(test.app.route() != Route::Main);
        test.closeWindow();
        QTRY_COMPARE(test.app.route(), Route::Main);
    }

    void startsWithoutAWindowForThoseWhoWantThat() {
        LifeForTests test({.preferences = [](auto &values) { values.startMinimized = true; }});
        test.life.start({});
        QTRY_COMPARE(test.app.session.service.contact(), Contact::Connected);
        QTest::qWait(50);
        QVERIFY(!test.app.window.isVisible());
        // Starting the app again is a way to the window that every desktop has.
        test.life.showWindow({});
        QVERIFY(QTest::qWaitForWindowActive(&test.app.window));
        QTRY_COMPARE(test.app.route(), Route::Main);
        QTRY_COMPARE(test.app.items(u"Page"_s).size(), 1);
    }

    void opensWhenThereIsNoAccount() {
        LifeForTests test({.scene = u"logged-out"_s,
                           .preferences = [](auto &values) { values.startMinimized = true; }});
        test.life.start({});
        QTRY_VERIFY(test.app.window.isVisible());
        // Also each time that the service comes back.
        test.closeWindow();
        test.app.service.kill();
        QTRY_COMPARE(test.app.session.service.contact(), Contact::Lost);
        QVERIFY(!test.app.window.isVisible());
        test.app.service.start(u"logged-out"_s);
        QTRY_VERIFY(test.app.window.isVisible());
    }

    void looksWhatIsNewWhenTheUserComesBack() {
        LifeForTests test;
        test.start();
        test.closeWindow();
        test.app.service.takeCalls();
        test.life.showWindow({});
        waitForCall(test.app.service, u"GetVersionInfo"_s);
    }

    void leavesTheServiceWhileTheComputerSleeps() {
        const Logind logind;
        LifeForTests test({.scene = u"connected"_s});
        test.start();
        QTRY_COMPARE(logind.asked, QStringList{u"sleep Krtek delay"_s});
        QTRY_VERIFY(logind.isDelayed());
        test.app.click(u"Connection details"_s);
        QTRY_VERIFY(test.app.route() != Route::Main);
        QSignalSpy lost(&test.app.session.service, &service::ServiceState::contactLost);

        logind.prepareForSleep(true);
        QTRY_VERIFY(!logind.isDelayed());
        QCOMPARE(lost, QList<QVariantList>{{true}});
        QVERIFY(!test.app.session.client.isConnected());
        QTRY_COMPARE(test.app.route(), Route::Launch);

        logind.prepareForSleep(false);
        QTRY_COMPARE(test.app.session.service.contact(), Contact::Connected);
        QTRY_COMPARE(test.app.route(), Route::Main);
        QTRY_COMPARE(logind.asked.size(), 2);
        QTRY_VERIFY(logind.isDelayed());
    }

    void disconnectsOnlyMullvadAndQuitsFromTheTray() {
        const Panel panel;
        LifeForTests test({.scene = u"both-connected"_s});
        test.start();
        QTRY_VERIFY(panel.registrations == 1 && panel.items().contains(u"Disconnect & quit"_s));
        test.app.service.holdNext(u"DisconnectTunnel"_s);
        panel.choose(u"Disconnect & quit"_s);
        QCOMPARE(test.app.waitForRequest(u"DisconnectTunnel"_s), u"desktop tray-disconnect-quit"_s);
        QCOMPARE(test.app.timesEnded, 0);
        test.app.service.release(u"DisconnectTunnel"_s);
        QTRY_COMPARE(test.app.timesEnded, 1);
        QVERIFY(test.app.session.wireGuard.tunnel()->enabled);
        QVERIFY(!test.app.service.takeCalls().contains(u"SetLocalNetworkAccess"_s));
    }

    // The tray says "disconnecting" already, but the service has refused each time.
    void asksOnceMoreToDisconnectBeforeItQuits() {
        const Panel panel;
        LifeForTests test({.scene = u"connected"_s});
        test.start();
        test.app.service.control(
            u"fail"_s,
            {{u"call"_s, u"DisconnectTunnel"_s}, {u"code"_s, u"UNAVAILABLE"_s}, {u"times"_s, 1}});
        auto &connection = test.app.session.connection;
        connection.disconnectTunnel(tunnel::DisconnectSource::TrayDisconnect);
        QCOMPARE(test.app.waitForRequest(u"DisconnectTunnel"_s), u"desktop tray-disconnect"_s);
        QCOMPARE(connection.state().phase, tunnel::Phase::Disconnecting);
        test.app.session.quit.startFromTray();
        QCOMPARE(test.app.waitForRequest(u"DisconnectTunnel"_s), u"desktop tray-disconnect-quit"_s);
        QTRY_COMPARE(test.app.timesEnded, 1);
    }

    void quitsAlsoWhenDisconnectingFails() {
        const Panel panel;
        LifeForTests test({.scene = u"connected"_s});
        test.start();
        QTRY_VERIFY(panel.registrations == 1 && panel.items().contains(u"Disconnect & quit"_s));
        test.app.service.failNext(u"DisconnectTunnel"_s, u"INTERNAL"_s);
        panel.choose(u"Disconnect & quit"_s);
        QTRY_COMPARE(test.app.timesEnded, 1);

        // Without the service there is nothing to disconnect.
        test.app.service.kill();
        QTRY_VERIFY(panel.items().contains(u"Quit"_s));
        panel.choose(u"Quit"_s);
        QTRY_COMPARE(test.app.timesEnded, 2);
    }

    void quitsWithAKey() {
        LifeForTests test({.scene = u"connected"_s});
        test.start();
        test.app.service.takeCalls();
        test.app.press(Qt::Key_Q, Qt::ControlModifier);
        QTRY_COMPARE(test.app.timesEnded, 1);
        // Mullvad stays connected.
        QVERIFY(!test.app.service.takeCalls().contains(u"DisconnectTunnel"_s));
    }

    void remembersThatTheChangesWereSeen() {
        AppForTests app({.showWindow = false, .changesSeen = false});
        {
            const app::AppLife life(app.session, app.mainWindow);
            QVERIFY(app.preferences.values().changelogDisplayedForVersion.isEmpty());
        }
        QCOMPARE(app.preferences.values().changelogDisplayedForVersion,
                 versions::shownVersion(productVersion()));
    }
};

QTEST_MAIN(AppLifeTest)
#include "tst_app-life.moc"
