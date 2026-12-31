// SPDX-License-Identifier: GPL-3.0-or-later
// The overview of the settings, and auto-connect and lockdown mode. The cases of settings-overview.spec.ts.
#include "page-steps.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QList<QSize> sizes{{800, 640}, {640, 480}};

void openAutoConnect(AppForTests &app) {
    openSettings(app);
    pressRow(app, u"Auto-connect & Lockdown mode"_s);
    QTRY_COMPARE(app.route(), Route::AutoConnect);
    QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
}

QQuickItem *quitButton(AppForTests &app) {
    auto *button = app.items(u"ActionButton"_s).last();
    // It is below what the window shows.
    button->forceActiveFocus(Qt::TabFocusReason);
    app.window.grabWindow();
    return button;
}

QString nameOf(QQuickItem *item) {
    return QAccessible::queryAccessibleInterface(item)->text(QAccessible::Name);
}

void changeNetworks(AppForTests &app, const QJsonObject &change) {
    app.service.control(u"change_settings"_s,
                        {{u"value"_s, QJsonObject{{u"local_network_access"_s, change}}}});
}

} // namespace

class SettingsPagesTest : public QObject {
    Q_OBJECT

private slots:
    void keepsEveryRowInPlace_data() {
        QTest::addColumn<QSize>("size");
        for (const auto &size : sizes)
            QTest::addRow("%d x %d", size.width(), size.height()) << size;
    }

    void keepsEveryRowInPlace() {
        QFETCH(QSize, size);
        AppForTests app;
        app.resize(size);
        openSettings(app);
        const auto expected = placesOf(app, u"ActionRow"_s);
        QCOMPARE(expected.size(), 16);
        for (const auto &scene :
             {u"first-start"_s, u"removed-device"_s, u"out-of-time"_s,
              u"split-dns-needs-attention"_s, u"upgrade-available"_s, u"tunnel-connected"_s}) {
            app.showScene(scene);
            QCOMPARE(app.isEnabled(u"DAITA"_s),
                     scene != u"first-start" && scene != u"removed-device");
            QCOMPARE(placesOf(app, u"ActionRow"_s), expected);
        }
        QCOMPARE(app.description(u"WireGuard settings"_s), u"On"_s);
        for (const auto *row : app.items(u"ActionRow"_s)) {
            const auto *title = row->findChild<QQuickItem *>(u"title"_s);
            QVERIFY2(!title->property("truncated").toBool(),
                     qPrintable(title->property("text").toString()));
        }
    }

    void dimsWhatNeedsAnAccount() {
        AppForTests app(u"first-start"_s);
        openSettings(app);
        for (const auto &name :
             {u"Mullvad settings"_s, u"DAITA"_s, u"Multihop"_s, u"Split tunneling"_s})
            QVERIFY(!app.isEnabled(name));
        for (const auto &name :
             {u"API access"_s, u"WireGuard settings"_s, u"Split DNS"_s, u"Local network sharing"_s})
            QVERIFY(app.isEnabled(name));
        // The keyboard skips them too.
        QCOMPARE(app.focusName(), u"Settings"_s);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"API access"_s);
    }

    void opensThePageOfEachRow() {
        AppForTests app;
        openSettings(app);
        const QList<std::pair<QString, Route>> pages{
            {u"Mullvad settings"_s, Route::VpnSettings},
            {u"DAITA"_s, Route::DaitaSettings},
            {u"Multihop"_s, Route::MultihopSettings},
            {u"API access"_s, Route::ApiAccessMethods},
            {u"WireGuard settings"_s, Route::WireGuardSettings},
            {u"Split DNS"_s, Route::SplitDns},
            {u"Split tunneling"_s, Route::SplitTunneling},
            {u"Local network sharing"_s, Route::LocalNetworkSharing},
            {u"Auto-connect & Lockdown mode"_s, Route::AutoConnect},
            {u"Ping"_s, Route::Ping},
            {u"DNS check"_s, Route::DnsCheck},
            {u"User interface settings"_s, Route::UserInterfaceSettings},
            {u"App info"_s, Route::AppInfo},
            {u"Report a problem"_s, Route::ProblemReport},
            {u"Privacy policy"_s, Route::PrivacyPolicy}};
        for (const auto &[name, route] : pages) {
            pressRow(app, name);
            QTRY_COMPARE(app.route(), route);
            QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
            app.click(u"Back"_s);
            QTRY_COMPARE(app.route(), Route::Settings);
            QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
        }
    }

    void opensSupportInTheBrowser() {
        AppForTests app;
        openSettings(app);
        QCOMPARE(app.description(u"FAQs & Guides"_s), u"Opens externally"_s);
        pressRow(app, u"FAQs & Guides"_s);
        QTRY_COMPARE(app.openedLinks,
                     (QList<QUrl>{QUrl(u"https://github.com/atmosphera-dev/krtek/wiki"_s)}));
        QCOMPARE(app.route(), Route::Settings);
    }

    void quitsWhenNothingIsConnected() {
        AppForTests app;
        openSettings(app);
        QCOMPARE(nameOf(quitButton(app)), u"Quit"_s);
        app.click(quitButton(app));
        QTRY_COMPARE(app.timesEnded, 1);
        QVERIFY(!app.service.takeCalls().contains(u"SetLocalNetworkAccess"_s));
    }

    void turnsOffBothConnectionsBeforeItQuits() {
        AppForTests app(u"both-connected"_s);
        openSettings(app);
        QCOMPARE(nameOf(quitButton(app)), u"Disconnect & quit"_s);
        app.service.takeCalls();
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.click(quitButton(app));
        app.waitForRequest(u"SetLocalNetworkAccess"_s);
        QVERIFY(!quitButton(app)->isEnabled());
        // Mullvad stays until WireGuard is off.
        QVERIFY(!app.service.takeCalls().contains(u"DisconnectTunnel"_s));
        QCOMPARE(app.timesEnded, 0);
        app.service.release(u"SetLocalNetworkAccess"_s);
        QTRY_COMPARE(app.timesEnded, 1);
        // The answer to the change can come before the event about it.
        QTRY_VERIFY(!app.session.wireGuard.tunnel()->enabled);
        QVERIFY(app.service.takeCalls().contains(u"DisconnectTunnel"_s));
    }

    void quitsAlsoWhenMullvadDoesNotAnswerWell() {
        AppForTests app(u"connected"_s);
        openSettings(app);
        app.service.failNext(u"DisconnectTunnel"_s, u"INTERNAL"_s);
        app.click(quitButton(app));
        QTRY_COMPARE(app.timesEnded, 1);
    }

    void staysOpenWhenWireGuardCanNotBeTurnedOff() {
        AppForTests app(u"both-connected"_s);
        openSettings(app);
        app.service.control(
            u"fail"_s,
            {{u"call"_s, u"SetLocalNetworkAccess"_s}, {u"code"_s, u"INTERNAL"_s}, {u"times"_s, 9}});
        auto *button = quitButton(app);
        const auto place = button->mapToItem(button->parentItem(), QPointF());
        app.click(button);
        app.waitFor(u"Not saved. The settings from before still apply."_s);
        QVERIFY(app.has(u"Not saved. The settings from before still apply."_s,
                        QAccessible::AlertMessage));
        QTRY_VERIFY(button->isEnabled());
        QCOMPARE(button->mapToItem(button->parentItem(), QPointF()), place);
        QCOMPARE(app.timesEnded, 0);
        QVERIFY(!app.service.takeCalls().contains(u"DisconnectTunnel"_s));
    }

    void turnsOffWireGuardBesideDamagedSplitDns() {
        AppForTests app(u"tunnel-connected"_s);
        openSettings(app);
        // Without a domain and a server.
        changeNetworks(app, {{u"split_dns"_s, QJsonObject{{u"enabled"_s, true}}}});
        QTRY_COMPARE(app.description(u"Split DNS"_s), u"Needs attention"_s);
        QCOMPARE(nameOf(quitButton(app)), u"Disconnect & quit"_s);
        app.click(quitButton(app));
        QTRY_COMPARE(app.timesEnded, 1);
        // The answer to the change can come before the event about it.
        QTRY_VERIFY(!app.session.wireGuard.tunnel()->enabled);
    }

    void doesNotPromiseWhatItCanNotDo() {
        AppForTests app(u"tunnel-connected"_s);
        openSettings(app);
        QCOMPARE(nameOf(quitButton(app)), u"Disconnect & quit"_s);
        // A range that isn't local: this app can't read the settings any more.
        const QJsonObject rule{{u"id"_s, u"aaaaaaaa-0000-4000-8000-000000000001"_s},
                               {u"cidrs"_s, QJsonArray{u"8.8.8.0/24"_s}}};
        changeNetworks(app, {{u"rules"_s, QJsonArray{rule}}});
        QTRY_COMPARE(nameOf(quitButton(app)), u"Quit"_s);
        app.click(quitButton(app));
        QTRY_COMPARE(app.timesEnded, 1);
        QVERIFY(!app.service.takeCalls().contains(u"SetLocalNetworkAccess"_s));
    }

    void quitsWithoutAService() {
        AppForTests app(u"both-connected"_s);
        app.service.kill();
        QTRY_COMPARE(app.route(), Route::Launch);
        QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
        openSettings(app);
        QVERIFY(quitButton(app)->isEnabled());
        app.click(quitButton(app));
        QTRY_COMPARE(app.timesEnded, 1);
    }

    void turnsOnAutoConnectOnlyWithAnAccount() {
        AppForTests app;
        openAutoConnect(app);
        QCOMPARE(app.description(u"Auto-connect"_s),
                 u"Automatically connect to a server when the app launches."_s);
        app.click(u"Auto-connect"_s, QAccessible::CheckBox);
        QVERIFY(app.isChecked(u"Auto-connect"_s));
        QVERIFY(app.preferences.values().autoConnect);
        const auto places = placesOf(app, u"SwitchRow"_s);
        app.showScene(u"first-start"_s);
        QVERIFY(!app.isEnabled(u"Auto-connect"_s));
        QVERIFY(app.isEnabled(u"Lockdown mode"_s));
        QCOMPARE(placesOf(app, u"SwitchRow"_s), places);
    }

    void asksBeforeLockdownModeIsTurnedOn() {
        AppForTests app(u"first-start"_s);
        openAutoConnect(app);
        const auto press = [&app](const QString &name) {
            app.waitFor(name);
            app.click(name, QAccessible::Button);
        };
        app.click(u"Lockdown mode"_s, QAccessible::CheckBox);
        app.waitFor(u"Enable anyway"_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Enable anyway"_s));
        QCOMPARE(app.focusName(), u"Lockdown mode"_s);
        QCOMPARE(app.route(), Route::AutoConnect);
        QVERIFY(!app.service.takeCalls().contains(u"SetLockdownMode"_s));

        app.click(u"Lockdown mode"_s, QAccessible::CheckBox);
        press(u"Enable anyway"_s);
        QTRY_VERIFY(app.isChecked(u"Lockdown mode"_s));
        // Off without a question.
        QTRY_VERIFY(!app.has(u"Enable anyway"_s));
        app.click(u"Lockdown mode"_s, QAccessible::CheckBox);
        QTRY_VERIFY(!app.isChecked(u"Lockdown mode"_s));
        QCOMPARE(app.service.takeCalls().count(u"SetLockdownMode"_s), 2);
    }

    void explainsLockdownMode() {
        AppForTests app;
        openAutoConnect(app);
        app.click(u"More information"_s);
        app.waitFor(u"Got it!"_s);
        QVERIFY(
            app.has(u"With Lockdown Mode enabled, you must be connected to a Mullvad VPN server to "
                    "be able to reach the internet. Manually disconnecting or quitting the app "
                    "will block your connection."_s));
        QVERIFY(!app.isChecked(u"Lockdown mode"_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Got it!"_s));
        QCOMPARE(app.route(), Route::AutoConnect);
        QCOMPARE(app.focusName(), u"More information"_s);
    }
};

QTEST_MAIN(SettingsPagesTest)
#include "tst_settings-pages.moc"
