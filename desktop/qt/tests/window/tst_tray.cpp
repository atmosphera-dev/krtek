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

TrayImages imagesOf(const QString &icon) {
    const QImage image(u":/krtek/tray/"_s + icon);
    if (image.isNull())
        qFatal("There is no %ls", qUtf16Printable(icon));
    return {app::toTrayImage(image)};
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
    Tray tray{session.catalog, session.preferences, session.service,
              session.account, session.connection,  QDBusConnection::sessionBus()};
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
        QTRY_VERIFY(panel.shows(u"lock-1.png"_s));
    }

    void followsTheTunnel() {
        Panel panel;
        TrayForTests test(u"logged-in"_s);
        QTRY_COMPARE(panel.registrations, 1);
        QTRY_VERIFY(panel.shows(u"lock-1.png"_s));
        QCOMPARE(panel.tooltip(), u"Disconnected"_s);
        const QStringList disconnected{u"Open Krtek"_s,  u"-"_s, u"Connect"_s, u"*Reconnect"_s,
                                       u"*Disconnect"_s, u"-"_s, u"Quit"_s};
        QCOMPARE(panel.items(), disconnected);

        QList<TrayImages> seen;
        connect(&test.tray.item(), &app::TrayItem::NewIcon, this,
                [&] { seen << test.tray.item().images(); });
        panel.choose(u"Connect"_s);
        waitForCall(test.test.service, u"ConnectTunnel"_s);
        QTRY_VERIFY(panel.shows(u"lock-9.png"_s));
        // The lock closes in steps.
        for (int frame = 2; frame <= 9; ++frame)
            QCOMPARE(seen.value(frame - 2), imagesOf(u"lock-%1.png"_s.arg(frame)));
        QTRY_VERIFY(panel.tooltip().startsWith(u"Connected. "_s));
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
        // What can't be chosen does nothing.
        panel.choose(u"*Disconnect"_s);
        QTest::qWait(50);
        QVERIFY(!test.test.service.takeCalls().contains(u"DisconnectTunnel"_s));
    }

    void tellsThePanelWhatHasChanged() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"lock-9.png"_s));
        auto &item = test.tray.item();
        QSignalSpy icons(&item, &app::TrayItem::NewIcon);
        QSignalSpy tooltips(&item, &app::TrayItem::NewToolTip);
        QSignalSpy menus(&item.menu(), &app::TrayMenu::ItemsPropertiesUpdated);
        test.test.service.showScene(u"disconnecting"_s);
        QTRY_VERIFY(panel.shows(u"lock-10.png"_s));
        QCOMPARE(icons.size(), 1);
        QVERIFY(!tooltips.isEmpty());
        QVERIFY(!menus.isEmpty());
    }

    void changesItsColor() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"lock-9.png"_s));
        test.tray.setDot(true);
        QVERIFY(panel.shows(u"lock-9_notification.png"_s));
        test.test.preferences.change([](auto &values) { values.monochromaticIcon = true; });
        QVERIFY(panel.shows(u"lock-9_white_notification.png"_s));
        test.tray.setDot(false);
        QVERIFY(panel.shows(u"lock-9_white.png"_s));
        test.test.preferences.change([](auto &values) { values.monochromaticIcon = false; });
        QVERIFY(panel.shows(u"lock-9.png"_s));
    }

    void speaksTheLanguageOfTheUser() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"lock-9.png"_s));
        test.test.catalog.setLanguage(u"de"_s);
        QVERIFY(panel.items().contains(u"Verbindung trennen"_s));
        QVERIFY(panel.tooltip().startsWith(u"Verbunden. "_s));
    }

    // It only knows Mullvad, as the old app.
    void saysNothingAboutWireGuard() {
        Panel panel;
        const TrayForTests test(u"tunnel-connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"lock-1.png"_s));
        QCOMPARE(panel.tooltip(), u"Disconnected"_s);
    }

    void saysWhenTheServiceIsGone() {
        Panel panel;
        TrayForTests test(u"connected"_s);
        QTRY_VERIFY(panel.registrations == 1 && panel.shows(u"lock-9.png"_s));
        test.test.service.kill();
        QTRY_COMPARE(panel.tooltip(), u"Disconnected from system service"_s);
        QTRY_VERIFY(panel.shows(u"lock-1.png"_s));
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
        const Tray tray(catalog, preferences, service, account, connection,
                        QDBusConnection::sessionBus());
        QTRY_COMPARE(panel.registrations, 1);
        QVERIFY(panel.shows(u"lock-placeholder.png"_s));
        QCOMPARE(panel.tooltip(), u"Krtek"_s);
        QCOMPARE(panel.items().first(), u"Open Krtek"_s);
        QTRY_VERIFY(panel.shows(u"lock-1.png"_s));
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
