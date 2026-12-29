// SPDX-License-Identifier: GPL-3.0-or-later
// The icon in the tray, as a panel sees it.
#include "bus-peer.h"
#include "session-for-tests.h"
#include "tray.h"

#include <QDBusContext>
#include <QImage>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;
using app::MenuLayout;
using app::MenuPropertiesList;
using app::Tray;
using app::TrayImages;

namespace {

const QString watcherName = u"org.kde.StatusNotifierWatcher"_s;
const QString itemInterface = u"org.kde.StatusNotifierItem"_s;
const QString menuInterface = u"com.canonical.dbusmenu"_s;

// A mole in all its sizes, or a single picture.
TrayImages imagesOf(const QString &icon) {
    const auto read = [](const QString &file) {
        const QImage image(u":/krtek/tray/"_s + file);
        if (image.isNull())
            qFatal("There is no %ls", qUtf16Printable(file));
        return app::toTrayImage(image);
    };
    if (icon.endsWith(u".png"))
        return {read(icon)};
    TrayImages images;
    for (const int size : {16, 32, 48, 64})
        images << read(u"%1-%2.png"_s.arg(icon).arg(size));
    return images;
}

// The panel, with only the part that a program sees.
class Panel : public QObject, protected QDBusContext {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kde.StatusNotifierWatcher")

public:
    Panel() {
        if (!m_peer.bus.registerObject(u"/StatusNotifierWatcher"_s, this,
                                       QDBusConnection::ExportScriptableSlots))
            qFatal("The panel can't start");
        start();
    }

    void start() { m_peer.bus.registerService(watcherName); }
    void stop() {
        m_peer.bus.unregisterService(watcherName);
        registrations = 0;
    }

    QVariant property(const QString &name) const {
        return m_peer.property(m_service, m_path, itemInterface, name);
    }
    QDBusMessage item(const QString &method, const QVariantList &arguments) const {
        return m_peer.ask(m_service, m_path, itemInterface, method, arguments);
    }
    QDBusMessage menu(const QString &method, const QVariantList &arguments) const {
        const auto path = property(u"Menu"_s).value<QDBusObjectPath>().path();
        return m_peer.ask(m_service, path, menuInterface, method, arguments);
    }

    bool shows(const QString &icon) const {
        return qdbus_cast<TrayImages>(property(u"IconPixmap"_s)) == imagesOf(icon);
    }
    QString tooltip() const { return qdbus_cast<app::TrayTooltip>(property(u"ToolTip"_s)).title; }

    // The items as a panel lists them, with a star before those that can't be chosen.
    QStringList items() const {
        const auto answer = menu(u"GetLayout"_s, {0, -1, QStringList()});
        const auto layout = qdbus_cast<MenuLayout>(answer.arguments().value(1));
        QStringList texts;
        for (const auto &child : layout.children) {
            const auto item = qdbus_cast<MenuLayout>(child.variant()).properties;
            const bool isEnabled = item.value(u"enabled"_s, true).toBool();
            texts << (item.value(u"type"_s) == u"separator"_s
                          ? u"-"_s
                          : (isEnabled ? QString() : u"*"_s) + item.value(u"label"_s).toString());
        }
        return texts;
    }
    void choose(const QString &text) const {
        const auto id = static_cast<int>(items().indexOf(text)) + 1;
        if (id == 0)
            qFatal("The menu has no %ls", qUtf16Printable(text));
        menu(u"Event"_s, {id, u"clicked"_s, QVariant::fromValue(QDBusVariant(QString())), 0U});
    }

    int registrations = 0;

public slots:
    Q_SCRIPTABLE void RegisterStatusNotifierItem(const QString &path) {
        ++registrations;
        m_service = message().service();
        m_path = path;
    }

private:
    BusPeer m_peer{u"panel"_s};
    QString m_service;
    QString m_path;
};

struct TrayForTests {
    explicit TrayForTests(const QString &scene) : test(scene) {}

    SessionForTests test;
    app::Session &session = test.session;
    Tray tray{session.catalog,
              session.preferences,
              session.service,
              session.account,
              session.home,
              session.connection,
              QDBusConnection::sessionBus()};
};

} // namespace

class TrayTest : public QObject {
    Q_OBJECT

private slots:
    void introducesItself() {
        Panel panel;
        const TrayForTests test(u"logged-in"_s);
        QTRY_COMPARE(panel.registrations, 1);
        QCOMPARE(panel.property(u"Id"_s).toString(), QString::fromLatin1(appId));
        QCOMPARE(panel.property(u"Title"_s).toString(), u"Krtek"_s);
        QCOMPARE(panel.property(u"Status"_s).toString(), u"Active"_s);
        QCOMPARE(panel.property(u"ItemIsMenu"_s).toBool(), false);
        QCOMPARE(panel.menu(u"GetProperty"_s, {42, u"label"_s}).type(), QDBusMessage::ErrorMessage);
    }

    void comesBackWithThePanel() {
        const TrayForTests test(u"logged-in"_s);
        QTest::qWait(0);
        // No panel so far, and then one that starts, ends and starts again.
        Panel panel;
        QTRY_COMPARE(panel.registrations, 1);
        panel.stop();
        panel.start();
        QTRY_COMPARE(panel.registrations, 1);
        QTRY_VERIFY(panel.shows(u"disconnected"_s));
    }

    void followsTheTunnel() {
        Panel panel;
        TrayForTests test(u"logged-in"_s);
        QTRY_COMPARE(panel.registrations, 1);
        QTRY_VERIFY(panel.shows(u"disconnected"_s));
        QCOMPARE(panel.tooltip(), u"Disconnected"_s);
        const QStringList disconnected{u"Open Krtek"_s,  u"-"_s, u"Connect"_s, u"*Reconnect"_s,
                                       u"*Disconnect"_s, u"-"_s, u"Quit"_s};
        QCOMPARE(panel.items(), disconnected);

        QList<TrayImages> seen;
        connect(&test.tray.item(), &app::TrayItem::NewIcon, this,
                [&] { seen << test.tray.item().images(); });
        panel.choose(u"Connect"_s);
        waitForCall(test.test.service, u"ConnectTunnel"_s);
        QTRY_VERIFY(panel.shows(u"mullvad"_s));
        // Grass grows on the way there: it is neither of the two pictures at first.
        QVERIFY(seen.size() > 2);
        QCOMPARE(seen.last(), imagesOf(u"mullvad"_s));
        for (const auto &step : std::as_const(seen))
            QCOMPARE(step.size(), 4);
        QVERIFY(seen[seen.size() / 2] != imagesOf(u"disconnected"_s) &&
                seen[seen.size() / 2] != imagesOf(u"mullvad"_s));
        QTRY_VERIFY(panel.tooltip().startsWith(u"Connected - Mullvad - "_s));
        QCOMPARE(panel.items(), (QStringList{u"Open Krtek"_s, u"-"_s, u"*Connect"_s, u"Reconnect"_s,
                                             u"Disconnect"_s, u"-"_s, u"Disconnect & quit"_s}));

        panel.choose(u"Reconnect"_s);
        waitForCall(test.test.service, u"ReconnectTunnel"_s);
        QTRY_VERIFY(panel.items().contains(u"Disconnect"_s));
        panel.choose(u"Disconnect"_s);
        QString source;
        QVERIFY(QTest::qWaitFor([&] {
            source = test.test.service.takeRequest(u"DisconnectTunnel"_s).toString();
            return !source.isEmpty();
        }));
        QCOMPARE(source, u"desktop tray-disconnect"_s);
        QTRY_COMPARE(panel.items(), disconnected);
        // What can't be chosen does nothing, whatever a panel sends.
        QSignalSpy chosen(&test.tray.item().menu(), &app::TrayMenu::chosen);
        panel.choose(u"*Disconnect"_s);
        panel.choose(u"Connect"_s);
        QTRY_COMPARE(chosen.size(), 1);
        QCOMPARE(chosen.first().first().value<desktop::TrayAction>(), desktop::TrayAction::Connect);
    }

    void tellsThePanelWhatHasChanged() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        test.tray.setReducedMotion(true);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"mullvad"_s));
        auto &item = test.tray.item();
        QSignalSpy icons(&item, &app::TrayItem::NewIcon);
        QSignalSpy tooltips(&item, &app::TrayItem::NewToolTip);
        QSignalSpy menus(&item.menu(), &app::TrayMenu::ItemsPropertiesUpdated);
        test.test.service.showScene(u"disconnecting"_s);
        QTRY_VERIFY(panel.shows(u"disconnected"_s));
        QCOMPARE(icons.size(), 1);
        QVERIFY(!tooltips.isEmpty());
        QVERIFY(!menus.isEmpty());
    }

    void hasADot() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"mullvad"_s));
        test.tray.setDot(true);
        const auto dotted = qdbus_cast<TrayImages>(panel.property(u"IconPixmap"_s));
        const auto plain = imagesOf(u"mullvad"_s);
        QCOMPARE(dotted.size(), plain.size());
        for (qsizetype i = 0; i < plain.size(); ++i) {
            const auto pixel = [size = plain[i].width](const app::TrayImage &image, qreal x,
                                                       qreal y) {
                return image.pixels.mid((int(y * size) * size + int(x * size)) * 4, 4);
            };
            QCOMPARE(pixel(dotted[i], 0.76, 0.77), QByteArray::fromHex("ffffd524"));
            // The hat stays as it is.
            QCOMPARE(pixel(dotted[i], 0.4, 0.2), pixel(plain[i], 0.4, 0.2));
        }
        test.tray.setDot(false);
        QVERIFY(panel.shows(u"mullvad"_s));
    }

    void hasALockInsteadOfColors() {
        Panel panel;
        TrayForTests test(u"tunnel-connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"wireguard"_s));
        test.test.preferences.change([](auto &values) { values.monochromaticIcon = true; });
        QVERIFY(panel.shows(u"lock-9_white.png"_s));
        test.tray.setDot(true);
        QVERIFY(panel.shows(u"lock-9_white_notification.png"_s));
        test.test.service.showScene(u"tunnel-saved"_s);
        QTRY_VERIFY(panel.shows(u"lock-1_white_notification.png"_s));
        test.test.preferences.change([](auto &values) { values.monochromaticIcon = false; });
        test.tray.setDot(false);
        QTRY_VERIFY(panel.shows(u"disconnected"_s));
    }

    // The mole changes for as long as it takes, but stands still for those who want less motion.
    void showsThatSomethingConnects() {
        Panel panel;
        TrayForTests test(u"logged-in"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"disconnected"_s));
        test.test.service.showScene(u"connecting"_s);
        QSignalSpy icons(&test.tray.item(), &app::TrayItem::NewIcon);
        constexpr int stepsOfAWipe = 16;
        QTRY_VERIFY(icons.size() > stepsOfAWipe);
        test.tray.setReducedMotion(true);
        QVERIFY(panel.shows(u"mullvad"_s));
        QTest::qWait(Tray::pace * 2);
        icons.clear();
        QTest::qWait(Tray::pace * 2);
        QVERIFY(icons.isEmpty());
        test.tray.setReducedMotion(false);
        QTRY_VERIFY(!icons.isEmpty());
    }

    void speaksTheLanguageOfTheUser() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"mullvad"_s));
        test.test.catalog.setLanguage(u"de"_s);
        QVERIFY(panel.items().contains(u"Verbindung trennen"_s));
        QVERIFY(panel.tooltip().startsWith(u"Verbunden - Mullvad - "_s));
    }

    void knowsWireGuardToo() {
        Panel panel;
        const TrayForTests test(u"tunnel-connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"wireguard"_s));
        QCOMPARE(panel.tooltip(), u"Connected - WireGuard"_s);
        // The menu is about Mullvad.
        QVERIFY(panel.items().contains(u"Connect"_s));
        QCOMPARE(panel.items().last(), u"Quit"_s);
    }

    void saysWhenTheServiceIsGone() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"mullvad"_s));
        test.test.service.kill();
        QTRY_COMPARE(panel.tooltip(), u"Disconnected from system service"_s);
        QTRY_VERIFY(panel.shows(u"disconnected"_s));
        QCOMPARE(panel.items(),
                 (QStringList{u"Open Krtek"_s, u"-"_s, u"*Connect"_s, u"*Reconnect"_s,
                              u"*Disconnect"_s, u"-"_s, u"Quit"_s}));
    }

    void waitsForTheFirstState() {
        Panel panel;
        const Catalog catalog;
        Preferences preferences;
        service::DaemonClient client({.socket = u"/nothing-here"_s});
        service::ServiceState service(client);
        app::Account account(client, service);
        app::Connection connection(client, service, account);
        Navigation navigation;
        app::PolicySaver saver(client, service, navigation);
        const app::WireGuard wireGuard(service, saver);
        const app::Home home(service, account, connection, wireGuard);
        const Tray tray(catalog, preferences, service, account, home, connection,
                        QDBusConnection::sessionBus());
        QTRY_COMPARE(panel.registrations, 1);
        QVERIFY(panel.shows(u"lock-placeholder.png"_s));
        QCOMPARE(panel.tooltip(), u"Krtek"_s);
        QCOMPARE(panel.items().first(), u"Open Krtek"_s);
        QTRY_VERIFY(panel.shows(u"disconnected"_s));
        QCOMPARE(panel.tooltip(), u"Disconnected from system service"_s);
    }

    void tellsWhatWasClicked() {
        Panel panel;
        TrayForTests test(u"logged-in"_s);
        QTRY_COMPARE(panel.registrations, 1);
        QSignalSpy clicked(&test.tray, &Tray::clicked);
        panel.item(u"ProvideXdgActivationToken"_s, {u"token"_s});
        panel.item(u"Activate"_s, {1, 1});
        panel.item(u"Activate"_s, {1, 1});
        // The token counts for one click.
        QCOMPARE(clicked, (QList<QVariantList>{{u"token"_s}, {QString()}}));

        QSignalSpy open(&test.tray, &Tray::openRequested);
        QSignalSpy quit(&test.tray, &Tray::quitRequested);
        panel.choose(u"Open Krtek"_s);
        QTRY_COMPARE(open.size(), 1);
        panel.choose(u"Quit"_s);
        QTRY_COMPARE(quit.size(), 1);
    }
};

QTEST_GUILESS_MAIN(TrayTest)
#include "tst_tray.moc"
