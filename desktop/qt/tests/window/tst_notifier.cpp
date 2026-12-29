// SPDX-License-Identifier: GPL-3.0-or-later
// The notifications, as the desktop's service for them gets them.
#include "bus-peer.h"
#include "notifier.h"
#include "session-for-tests.h"

#include <QDBusContext>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;
using app::Notifier;

namespace {

const QString serviceName = u"org.freedesktop.Notifications"_s;
const QString servicePath = u"/org/freedesktop/Notifications"_s;

// It speaks only when the test wants it to.
class NotificationService : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.Notifications")

public:
    struct Shown {
        QString title;
        QString text;
        QVariantMap hints;
        int timeout = 0;
    };

    NotificationService() {
        if (!m_peer.bus.registerObject(servicePath, this, QDBusConnection::ExportScriptableSlots) ||
            !m_peer.bus.registerService(serviceName))
            qFatal("The service for notifications can't start");
    }

    void send(const QString &signal, const QVariantList &arguments) const {
        auto message = QDBusMessage::createSignal(servicePath, serviceName, signal);
        message.setArguments(arguments);
        m_peer.bus.send(message);
    }
    void stop() { m_peer.bus.unregisterService(serviceName); }
    // The questions that were held back, one after the other.
    void answer() {
        for (const auto &[message, number] : std::exchange(m_open, {}))
            m_peer.bus.send(message.createReply(number));
    }
    QStringList texts() const {
        QStringList all;
        for (const auto &notification : visible)
            all << notification.text;
        return all;
    }

    bool isSilent = false;
    int asked = 0;
    QMap<uint, Shown> visible;

public slots:
    Q_SCRIPTABLE uint Notify(const QString &, uint, const QString &, const QString &title,
                             const QString &text, const QStringList &, const QVariantMap &hints,
                             int timeout) {
        ++asked;
        const uint number = ++m_last;
        visible.insert(number, {title, text, hints, timeout});
        if (isSilent) {
            setDelayedReply(true);
            m_open << std::pair(message(), number);
        }
        return number;
    }
    Q_SCRIPTABLE void CloseNotification(uint number) {
        if (visible.remove(number))
            send(u"NotificationClosed"_s, {number, 3U});
    }

private:
    BusPeer m_peer{u"notifications"_s};
    QList<std::pair<QDBusMessage, uint>> m_open;
    uint m_last = 40;
};

struct NotifierForTests {
    explicit NotifierForTests(const QString &scene,
                              const app::Account::Clock &clock = &QDateTime::currentDateTimeUtc)
        : test(scene, {}, clock) {
        QObject::connect(&notifier, &Notifier::dotChanged, &notifier,
                         [this](bool hasDot) { dot = hasDot; });
    }

    SessionForTests test;
    app::Session &session = test.session;
    bool isWindowVisible = false;
    bool dot = false;
    Notifier notifier{session.catalog,
                      session.preferences,
                      session.service,
                      session.account,
                      session.connection,
                      session.versions,
                      session.links,
                      QDBusConnection::sessionBus(),
                      [this] { return isWindowVisible; }};
};

} // namespace

class NotifierTest : public QObject {
    Q_OBJECT

private slots:
    void tellsWhatTheTunnelDoes() {
        NotificationService desktop;
        NotifierForTests test(u"logged-in"_s);
        test.test.service.showScene(u"connected"_s);
        QTRY_COMPARE(desktop.visible.size(), 1);
        const auto shown = desktop.visible.first();
        QCOMPARE(shown.title, u"Krtek"_s);
        QVERIFY2(shown.text.startsWith(u"Connected to se-"), qPrintable(shown.text));
        QCOMPARE(shown.hints.value(u"desktop-entry"_s).toString(), QString::fromLatin1(appId));
        QCOMPARE(shown.hints.value(u"suppress-sound"_s).toBool(), true);
        QVERIFY(shown.hints.contains(u"image-data"_s));
        QCOMPARE(shown.timeout, -1);
        QVERIFY(!test.dot);

        test.test.service.showScene(u"not-blocked"_s);
        QTRY_VERIFY(test.dot);
        QTRY_VERIFY(desktop.visible.size() == 1 && desktop.visible.first().timeout == 0);
        // Lockdown mode is what the user wants.
        test.test.service.showScene(u"locked-down"_s);
        QTRY_VERIFY(desktop.visible.isEmpty());
        QVERIFY(!test.dot);
    }

    void saysThatNothingIsBlocked() {
        NotificationService desktop;
        NotifierForTests test(u"logged-in"_s);
        test.test.service.showScene(u"blocked"_s);
        QTRY_COMPARE(desktop.visible.size(), 1);
        // Nothing else may say that Mullvad blocks.
        test.test.service.showScene(u"blocked-without-firewall"_s);
        QTRY_VERIFY(!desktop.texts().isEmpty() &&
                    desktop.texts().first().startsWith(u"The system refused the firewall"_s));
        QCOMPARE(desktop.visible.size(), 1);
        QVERIFY(test.dot);
        test.test.service.showScene(u"locked-down"_s);
        QTRY_VERIFY(desktop.visible.isEmpty());
        QVERIFY(!test.dot);
    }

    void saysNothingWhileTheWindowIsOpen() {
        NotificationService desktop;
        NotifierForTests test(u"logged-in"_s);
        test.isWindowVisible = true;
        test.test.service.showScene(u"not-blocked"_s);
        QTRY_VERIFY(test.dot);
        QTest::qWait(50);
        QCOMPARE(desktop.asked, 0);
    }

    void followsTheSetting() {
        NotificationService desktop;
        NotifierForTests test(u"logged-in"_s);
        test.test.preferences.change(
            [](auto &values) { values.enableSystemNotifications = false; });
        test.test.service.showScene(u"connected"_s);
        QTRY_COMPARE(test.session.connection.state().phase, tunnel::Phase::Connected);
        test.test.service.showScene(u"unprotected"_s);
        QTRY_COMPARE(desktop.visible.size(), 1);
        QVERIFY(desktop.texts().first().startsWith(u"Private ranges are not protected."));
        QCOMPARE(desktop.asked, 1);
        test.test.preferences.change([](auto &values) { values.enableSystemNotifications = true; });
    }

    void opensTheAppOrThePage() {
        NotificationService desktop;
        NotifierForTests test(u"logged-in"_s);
        QSignalSpy open(&test.notifier, &Notifier::openRequested);
        test.test.service.showScene(u"not-blocked"_s);
        QTRY_COMPARE(desktop.visible.size(), 1);
        // The answer with the number has to be here before a click on it.
        QTest::qWait(50);
        const uint error = desktop.visible.firstKey();
        desktop.send(u"ActivationToken"_s, {error, u"token"_s});
        desktop.send(u"ActionInvoked"_s, {error, u"default"_s});
        QTRY_COMPARE(open, QList<QVariantList>{{u"token"_s}});
        desktop.send(u"ActionInvoked"_s, {error + 1000, u"default"_s});

        test.test.service.showScene(u"upgrade-available"_s);
        test.session.service.readVersionInfo();
        QTRY_VERIFY(desktop.texts().join(u' ').contains(u"Update available."));
        QTest::qWait(50);
        desktop.send(u"ActionInvoked"_s, {desktop.visible.lastKey(), u"default"_s});
        QTRY_COMPARE(test.test.openedLinks,
                     QList{QUrl(u"https://github.com/atmosphera-dev/krtek/releases"_s)});
        QCOMPARE(open.size(), 1);
    }

    void remindsOfTheTime() {
        NotificationService desktop;
        NotifierForTests test(u"close-to-expiry"_s);
        test.session.account.readTimeAgain();
        QTRY_VERIFY(desktop.texts().join(u' ').contains(u"Account credit expires in 1 day."));
        QTRY_VERIFY(test.dot);
        // Somebody has logged out, so it is nobody's time any more.
        test.test.service.showScene(u"logged-out"_s);
        QTRY_VERIFY(!desktop.texts().join(u' ').contains(u"Account credit"));
        QTRY_VERIFY(!test.dot);
    }

    // Not with the next look at the account, which can be an hour later.
    void remindsAgainWhenItIsDue() {
        NotificationService desktop;
        std::chrono::milliseconds ahead{0};
        NotifierForTests test(u"close-to-expiry"_s, [&ahead] {
            return QDateTime::currentDateTimeUtc().addDuration(ahead);
        });
        test.session.account.readTimeAgain();
        QTRY_COMPARE(desktop.asked, 1);
        // The computer has slept until shortly before that.
        ahead = std::chrono::hours(12) - std::chrono::seconds(3);
        QTRY_COMPARE_WITH_TIMEOUT(desktop.asked, 2, 20'000);
        QVERIFY2(desktop.texts().last().startsWith(u"Account credit expires in"),
                 qPrintable(desktop.texts().last()));
    }

    void saysOnceThatTheTimeIsOver() {
        NotificationService desktop;
        NotifierForTests test(u"out-of-time"_s);
        test.session.account.readTimeAgain();
        QTRY_VERIFY(desktop.texts().contains(u"Account is out of time"_s));
        const int asked = desktop.asked;
        test.session.account.readTimeAgain();
        waitForCall(test.test.service, u"GetAccountData"_s);
        QTest::qWait(50);
        QCOMPARE(desktop.asked, asked);
    }

    // Until then the error of the tunnel tells it.
    void saysThatTheTimeIsOverWhenMullvadIsOff() {
        NotificationService desktop;
        NotifierForTests test(u"out-of-time-blocked"_s);
        const auto over = u"Account is out of time"_s;
        test.session.account.readTimeAgain();
        QTRY_VERIFY(test.session.account.expiry().has_value());
        QTRY_COMPARE(test.session.connection.state().phase, tunnel::Phase::Error);
        QVERIFY(!desktop.texts().contains(over));
        // Nothing reads the time from here on.
        test.session.connection.disconnectTunnel(tunnel::DisconnectSource::DisconnectButton);
        QTRY_COMPARE(test.session.connection.state().phase, tunnel::Phase::Disconnected);
        QTRY_VERIFY(desktop.texts().contains(over));
    }

    void saysThatTheServiceIsGone() {
        NotificationService desktop;
        NotifierForTests test(u"connected"_s);
        test.test.service.kill();
        const auto lost = u"Connection might be unsecured. App lost contact with system service, "
                          u"please troubleshoot."_s;
        QTRY_COMPARE(desktop.texts(), QStringList{lost});
        QVERIFY(test.dot);
        // It is back, and that was all.
        test.test.service.start(u"logged-in"_s);
        QTRY_VERIFY(!desktop.texts().contains(lost));
        QVERIFY(!test.dot);
    }

    void saysNothingAboutALossWithoutMeaning() {
        NotificationService desktop;
        {
            NotifierForTests off(u"logged-in"_s);
            off.test.service.kill();
            QTRY_COMPARE(off.session.service.contact(), service::ServiceState::Contact::Lost);
        }
        NotifierForTests asleep(u"connected"_s);
        asleep.session.client.close();
        QTRY_COMPARE(asleep.session.service.contact(), service::ServiceState::Contact::Lost);
        QTest::qWait(50);
        QCOMPARE(desktop.texts().join(u' '), QString());
    }

    void closesAllWhenTheUserLooks() {
        NotificationService desktop;
        NotifierForTests test(u"logged-in"_s);
        test.test.service.showScene(u"not-blocked"_s);
        QTRY_COMPARE(desktop.visible.size(), 1);
        QTest::qWait(50);
        test.notifier.onWindowActive();
        QTRY_VERIFY(desktop.visible.isEmpty());
        // The error is still there.
        QVERIFY(test.dot);
    }

    void closesOneThatTheDesktopHasNotAnsweredYet() {
        NotificationService desktop;
        desktop.isSilent = true;
        NotifierForTests test(u"logged-in"_s);
        test.test.service.showScene(u"not-blocked"_s);
        QTRY_COMPARE(desktop.visible.size(), 1);
        test.notifier.onWindowActive();
        QTest::qWait(50);
        QCOMPARE(desktop.visible.size(), 1);
        desktop.answer();
        QTRY_VERIFY(desktop.visible.isEmpty());
    }

    // The old app stood still for minutes.
    void neverWaitsForTheDesktop() {
        NotificationService desktop;
        desktop.isSilent = true;
        NotifierForTests test(u"logged-in"_s);
        test.test.service.showScene(u"not-blocked"_s);
        QTRY_COMPARE(desktop.asked, 1);
        // Everything goes on while the question is open.
        test.test.service.showScene(u"unprotected"_s);
        QTRY_VERIFY(desktop.texts().join(u' ').contains(u"Private ranges"));
        test.session.connection.connectTunnel();
        QTRY_COMPARE(test.session.connection.state().phase, tunnel::Phase::Connected);
        QTRY_VERIFY(desktop.texts().last().startsWith(u"Connected to"));
        // Not one of them has got an answer.
        QCOMPARE(desktop.visible.size(), desktop.asked);
    }

    void worksWithoutADesktop() {
        NotifierForTests test(u"logged-in"_s);
        test.test.service.showScene(u"not-blocked"_s);
        QTRY_VERIFY(test.dot);
        QTest::qWait(50);
        // One that comes later gets what is new, and one that goes takes everything along.
        NotificationService desktop;
        test.test.service.showScene(u"unprotected"_s);
        QTRY_VERIFY(!desktop.visible.isEmpty());
        QTest::qWait(50);
        desktop.stop();
        test.test.service.showScene(u"connected"_s);
        QTRY_COMPARE(test.session.connection.state().phase, tunnel::Phase::Connected);
    }

    void leavesNothingBehind() {
        NotificationService desktop;
        {
            NotifierForTests test(u"logged-in"_s);
            test.test.service.showScene(u"not-blocked"_s);
            QTRY_COMPARE(desktop.visible.size(), 1);
            QTest::qWait(50);
        }
        QTRY_VERIFY(desktop.visible.isEmpty());
    }
};

QTEST_GUILESS_MAIN(NotifierTest)
#include "tst_notifier.moc"
