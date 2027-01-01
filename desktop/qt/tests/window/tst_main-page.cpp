// SPDX-License-Identifier: GPL-3.0-or-later
// What the controls of the main page do. From test/e2e/mocked/main-layout, tunnel-state and
// feature-indicators.
#include "network-app.h"

#include <QJsonArray>
#include <QJsonObject>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

QString headline(AppForTests &app) {
    return app.item(u"headline"_s)->property("text").toString();
}

// The names on the Active features page.
QStringList rows(AppForTests &app) {
    QStringList names;
    for (auto *row : app.items(u"ActionRow"_s))
        names << row->property("title").toString();
    return names;
}

} // namespace

class MainPageTest : public QObject {
    Q_OBJECT

private slots:
    void showsEachStateOfMullvad() {
        AppForTests app;
        QCOMPARE(headline(app), u"Disconnected"_s);
        app.showScene(u"connecting"_s);
        QCOMPARE(headline(app), u"Connecting..."_s);
        app.showScene(u"disconnecting"_s);
        QCOMPARE(headline(app), u"Disconnecting..."_s);
        app.showScene(u"offline"_s);
        QCOMPARE(headline(app), u"Blocked"_s);
        app.showScene(u"connected"_s);
        QCOMPARE(headline(app), u"Connected"_s);
    }

    void switchesMullvad() {
        AppForTests app;
        app.service.takeCalls();
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QTRY_COMPARE(headline(app), u"Connected"_s);
        QVERIFY(app.isChecked(u"Mullvad"_s));
        QVERIFY(!app.isChecked(u"WireGuard"_s));
        QCOMPARE(app.description(u"Mullvad"_s, QAccessible::CheckBox), u"Connected"_s);
        QVERIFY(app.service.takeCalls().contains(u"ConnectTunnel"_s));
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QTRY_COMPARE(headline(app), u"Disconnected"_s);
        QCOMPARE(app.waitForRequest(u"DisconnectTunnel"_s), u"desktop gui-disconnect-button"_s);
    }

    // The app shows what comes next before the service has answered.
    void showsAtOnceWhatComesNext() {
        AppForTests app;
        app.service.holdNext(u"ConnectTunnel"_s);
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QCOMPARE(headline(app), u"Connecting..."_s);
        QVERIFY(app.isChecked(u"Mullvad"_s));
        app.release(u"ConnectTunnel"_s);
        QTRY_COMPARE(headline(app), u"Connected"_s);
        app.service.holdNext(u"DisconnectTunnel"_s);
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QCOMPARE(headline(app), u"Disconnecting..."_s);
        app.release(u"DisconnectTunnel"_s);
        QTRY_COMPARE(headline(app), u"Disconnected"_s);
    }

    void reconnects() {
        AppForTests app(u"connected"_s);
        app.service.takeCalls();
        app.click(u"Reconnect"_s);
        waitForCall(app.service, u"ReconnectTunnel"_s);
        QTRY_COMPARE(headline(app), u"Connected"_s);
    }

    void onlyOffersWhatMakesSense() {
        const QStringList live{u"Reconnect"_s, u"Active features"_s, u"Connection details"_s};
        AppForTests app;
        for (const auto &name : live)
            QVERIFY2(!app.isEnabled(name), qPrintable(name));
        QVERIFY(!app.isEnabled(u"WireGuard"_s));
        QVERIFY(app.isEnabled(u"Mullvad"_s));
        QVERIFY(app.isEnabled(u"Select location. Current location is Sweden"_s));
        for (const auto &scene : {u"connecting"_s, u"connected"_s}) {
            app.showScene(scene);
            for (const auto &name : live)
                QVERIFY2(app.isEnabled(name), qPrintable(scene + name));
        }
        for (const auto &scene : {u"out-of-time"_s, u"removed-device"_s}) {
            app.showScene(scene);
            QVERIFY(!app.isEnabled(u"Mullvad"_s));
            QVERIFY(!app.isEnabled(u"Select location. Current location is Sweden"_s));
        }
        // Whatever is on can be switched off.
        app.showScene(u"logged-out-blocked"_s);
        QVERIFY(app.isEnabled(u"Mullvad"_s));
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QTRY_COMPARE(headline(app), u"Disconnected"_s);
        QVERIFY(!app.isEnabled(u"Mullvad"_s));
        app.showScene(u"tunnel-without-keys"_s);
        QVERIFY(app.isEnabled(u"WireGuard"_s));
    }

    void switchesWireGuardOnItsOwn() {
        AppForTests app(u"tunnel-saved"_s);
        app.service.takeCalls();
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        QTRY_VERIFY(app.isChecked(u"WireGuard"_s));
        QTRY_COMPARE(app.description(u"WireGuard"_s, QAccessible::CheckBox), u"Connected"_s);
        QVERIFY(!app.isChecked(u"Mullvad"_s));
        QCOMPARE(app.service.takeCalls().count(u"SetLocalNetworkAccess"_s), 1);
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        QTRY_VERIFY(!app.isChecked(u"WireGuard"_s));
    }

    // A click is a press and a release. What the service tells between the two takes nothing away from it.
    void aClickOnWireGuardIsNotLost_data() {
        QTest::addColumn<QString>("event");
        QTest::addColumn<QSize>("size");
        for (const auto &size : bothSizes) {
            for (const auto &event :
                 {u"nothing"_s, u"no status yet"_s, u"tunnel"_s, u"local"_s, u"settings"_s,
                  u"Mullvad"_s, u"notice"_s, u"focus elsewhere"_s, u"window gets active"_s})
                QTest::addRow("%s, %d", qPrintable(event), size.width()) << event << size;
        }
    }
    void aClickOnWireGuardIsNotLost() {
        QFETCH(QString, event);
        QFETCH(QSize, size);
        NetworkApp app(
            {.scene = u"tunnel-saved"_s, .prepareService = [&event](FakeService &service) {
                 if (event != u"no status yet"_s)
                     return;
                 service.holdNext(u"GetHomeTunnelStatus"_s);
                 service.holdNext(u"GetLocalNetworkStatus"_s);
             }});
        app.resize(size);
        if (event == u"no status yet"_s)
            QVERIFY(!app.session.service.networks().tunnel);
        QWindow other;
        for (const bool on : {true, false}) {
            QTRY_VERIFY(app.isEnabled(u"WireGuard"_s));
            auto *control = app.control(u"WireGuard"_s, QAccessible::CheckBox);
            const auto place = control->mapToScene({control->width() / 2, 4}).toPoint();
            app.service.takeCalls();
            if (event == u"focus elsewhere"_s)
                app.control(u"Settings"_s)->forceActiveFocus(Qt::TabFocusReason);
            if (event == u"window gets active"_s) {
                other.show();
                other.requestActivate();
                QVERIFY(QTest::qWaitForWindowActive(&other));
            }
            QTest::mouseMove(&app.window, place);
            QTest::mousePress(&app.window, Qt::LeftButton, {}, place);
            if (event == u"tunnel"_s)
                app.sendStatus(u"home_tunnel_status"_s, {{u"connecting"_s, QJsonObject()}});
            if (event == u"local"_s)
                app.sendStatus(u"local_network_status"_s, {{u"forwarding"_s, u"ACTIVE"_s}});
            if (event == u"settings"_s)
                app.changePolicy(
                    {{u"split_dns"_s,
                      QJsonObject{{u"suffixes"_s, QJsonArray{on ? u"a"_s : u"b"_s}}}}});
            if (event == u"Mullvad"_s)
                app.session.connection.run(on ? home::MullvadAction::Connect
                                              : home::MullvadAction::Disconnect);
            if (event == u"notice"_s)
                app.sendStatus(u"home_tunnel_status"_s, {{u"error"_s, u"CARRIER_FAILED"_s}});
            if (event == u"window gets active"_s) {
                app.window.requestActivate();
                QVERIFY(QTest::qWaitForWindowActive(&app.window));
            }
            app.window.grabWindow();
            QTest::mouseRelease(&app.window, Qt::LeftButton, {}, place);
            QTRY_COMPARE(app.isChecked(u"WireGuard"_s), on);
            QCOMPARE(app.service.takeCalls().count(u"SetLocalNetworkAccess"_s), 1);
        }
    }

    // Qt ends every press in a window that gets inactive. Nothing may be left of it.
    void aWindowThatGetsInactiveEndsAClick() {
        AppForTests app(u"tunnel-saved"_s);
        auto *control = app.control(u"WireGuard"_s, QAccessible::CheckBox);
        const auto place = control->mapToScene({control->width() / 2, 4}).toPoint();
        app.service.takeCalls();
        QTest::mouseMove(&app.window, place);
        QTest::mousePress(&app.window, Qt::LeftButton, {}, place);
        QVERIFY(control->property("pressed").toBool());
        QWindow other;
        other.show();
        other.requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(&other));
        QVERIFY(!app.window.isActive());
        QVERIFY(!control->property("pressed").toBool());
        QTest::mouseRelease(&app.window, Qt::LeftButton, {}, place);

        app.window.requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(&app.window));
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        QTRY_VERIFY(app.isChecked(u"WireGuard"_s));
        // Only the second click has asked for anything.
        QCOMPARE(app.service.takeCalls().count(u"SetLocalNetworkAccess"_s), 1);
    }

    // Both are actions that a screen reader finds on a switch.
    void aScreenReaderCanSwitch() {
        AppForTests app(u"tunnel-saved"_s);
        bool on = false;
        for (const auto &action : {QAccessibleActionInterface::toggleAction(),
                                   QAccessibleActionInterface::pressAction()}) {
            auto *control = app.control(u"WireGuard"_s, QAccessible::CheckBox);
            auto *actions = QAccessible::queryAccessibleInterface(control)->actionInterface();
            QVERIFY2(actions->actionNames().contains(action), qPrintable(action));
            app.service.takeCalls();
            actions->doAction(action);
            on = !on;
            QTRY_COMPARE(app.isChecked(u"WireGuard"_s), on);
            QTRY_VERIFY(app.isEnabled(u"WireGuard"_s));
            QCOMPARE(app.service.takeCalls().count(u"SetLocalNetworkAccess"_s), 1);
        }
    }

    // One change at a time: the switch can't be used until the service has answered.
    void waitsForTheServiceBeforeTheNextChange() {
        AppForTests app(u"tunnel-saved"_s);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        QVERIFY(!app.isEnabled(u"WireGuard"_s));
        QVERIFY(!app.isChecked(u"WireGuard"_s));
        app.release(u"SetLocalNetworkAccess"_s);
        QTRY_VERIFY(app.isEnabled(u"WireGuard"_s) && app.isChecked(u"WireGuard"_s));
    }

    // Somebody else has changed something in the meantime, so the change is made again in that.
    void switchesInNewerSettings() {
        AppForTests app(u"tunnel-saved"_s);
        app.service.failNext(u"SetLocalNetworkAccess"_s, u"ABORTED"_s);
        app.service.takeCalls();
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        QTRY_VERIFY(app.isChecked(u"WireGuard"_s));
        QCOMPARE(app.service.takeCalls().count(u"SetLocalNetworkAccess"_s), 2);
        QVERIFY(!app.has(u"Not saved. The settings from before still apply."_s));
    }

    void switchesAfterTheServiceCameBack() {
        AppForTests app(u"tunnel-saved"_s);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        app.service.kill();
        app.service.start(u"tunnel-saved"_s);
        QTRY_VERIFY_WITH_TIMEOUT(app.isChecked(u"WireGuard"_s), 20'000);
        // The page stayed open all the time.
        QCOMPARE(app.route(), Route::Main);
    }

    void saysThatMullvadCouldNotBeTurnedOn() {
        AppForTests app(u"logged-in"_s);
        const auto text = [&app] {
            return app.item(u"notice-slot"_s)
                ->findChild<QObject *>(u"notice"_s)
                ->property("text")
                .toString();
        };
        // Not more than fit into ten seconds.
        app.service.control(
            u"fail"_s,
            {{u"call"_s, u"ConnectTunnel"_s}, {u"code"_s, u"UNAVAILABLE"_s}, {u"times"_s, 7}});
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        // For as long as it is tried, and then back to what it was.
        QCOMPARE(headline(app), u"Connecting..."_s);
        QTRY_COMPARE_WITH_TIMEOUT(
            text(), u"Krtek’s service does not answer. Mullvad may still be off."_s, 20'000);
        QCOMPARE_GT(app.service.takeCalls().count(u"ConnectTunnel"_s), 1);
        QCOMPARE(headline(app), u"Disconnected"_s);
        QVERIFY(!app.isChecked(u"Mullvad"_s));
        // The next try begins without the old message.
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QVERIFY(!text().contains(u"does not answer"_s));
        QTRY_COMPARE(headline(app), u"Connected"_s);
        QVERIFY(app.isChecked(u"Mullvad"_s));
    }

    void saysThatNothingIsBlocked() {
        AppForTests app(u"blocked-without-firewall"_s);
        const auto text = [&app] {
            return app.item(u"notice-slot"_s)
                ->findChild<QObject *>(u"notice"_s)
                ->property("text")
                .toString();
        };
        QTRY_VERIFY2(
            text().startsWith(u"The system refused the firewall, so nothing is blocked."_s),
            qPrintable(text()));
        QCOMPARE(headline(app), u"Not protected"_s);
        // Also while Mullvad says that all is well.
        app.showScene(u"connected-without-firewall"_s);
        QTRY_VERIFY2(text().startsWith(u"Another program has taken over"_s), qPrintable(text()));
        QCOMPARE(headline(app), u"Not protected"_s);
        app.showScene(u"blocked"_s);
        QTRY_COMPARE(headline(app), u"Blocked"_s);
        QVERIFY(!text().contains(u"nothing is blocked"_s));
    }

    void repeatsAClickWhileTheServiceIsAwayForAMoment() {
        AppForTests app(u"logged-in"_s);
        app.service.failNext(u"ConnectTunnel"_s, u"UNAVAILABLE"_s);
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        QTRY_COMPARE(app.session.connection.state().phase, tunnel::Phase::Connected);
        QCOMPARE(app.service.takeCalls().count(u"ConnectTunnel"_s), 2);
        QVERIFY(!app.session.connection.problem());
    }

    // Choosing a server also connects, while the switch is still being tried.
    void goesOnConnectingWhenThatIsWantedOnceMore() {
        AppForTests app;
        app.service.control(
            u"fail"_s,
            {{u"call"_s, u"ConnectTunnel"_s}, {u"code"_s, u"UNAVAILABLE"_s}, {u"times"_s, 2}});
        auto &connection = app.session.connection;
        const auto first = connection.connectTunnel();
        waitForCall(app.service, u"ConnectTunnel"_s);
        QCOMPARE(connection.state().phase, tunnel::Phase::Connecting);
        const auto second = connection.connectTunnel();
        QVERIFY(!first.isFinished() && !second.isFinished());
        QTRY_COMPARE_WITH_TIMEOUT(connection.state().phase, tunnel::Phase::Connected, 20'000);
        QTRY_VERIFY(first.isFinished() && second.isFinished());
        QVERIFY(first.result() && second.result());
    }

    void neverConnectsAfterADisconnect() {
        AppForTests app(u"logged-in"_s);
        app.service.control(
            u"fail"_s,
            {{u"call"_s, u"ConnectTunnel"_s}, {u"code"_s, u"UNAVAILABLE"_s}, {u"times"_s, 7}});
        app.click(u"Mullvad"_s, QAccessible::CheckBox);
        waitForCall(app.service, u"ConnectTunnel"_s);
        // From the tray, for example.
        app.session.connection.disconnectTunnel(tunnel::DisconnectSource::TrayDisconnect);
        waitForCall(app.service, u"DisconnectTunnel"_s);
        // Longer than the pause before the next try.
        QTest::qWait(1200);
        QVERIFY(!app.service.takeCalls().contains(u"ConnectTunnel"_s));
    }

    void saysWhyWireGuardWasNotSwitched() {
        AppForTests app(u"tunnel-saved"_s);
        app.service.control(u"fail"_s, {{u"call"_s, u"SetLocalNetworkAccess"_s},
                                        {u"code"_s, u"INTERNAL"_s},
                                        {u"times"_s, 10}});
        app.click(u"WireGuard"_s, QAccessible::CheckBox);
        QTRY_VERIFY(app.item(u"notice-slot"_s)
                        ->findChild<QObject *>(u"notice"_s)
                        ->property("text")
                        .toString()
                        .contains(u"Not saved."));
        QVERIFY(!app.isChecked(u"WireGuard"_s));
        QVERIFY(app.isEnabled(u"WireGuard"_s));
    }

    void showsTheRangesOrTheWayToAddATunnel() {
        AppForTests app;
        app.click(u"Add WireGuard tunnel"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Main);
        app.showScene(u"tunnel-saved"_s);
        QCOMPARE(app.description(u"Routed ranges"_s), u"10.8.0.0/24"_s);
    }

    void opensLoginOrTheLocations() {
        AppForTests app(u"logged-out"_s);
        app.click(app.items(u"ActionRow"_s).first());
        QTRY_COMPARE(app.route(), Route::Login);
        app.press(Qt::Key_Escape);
        QTRY_COMPARE(app.route(), Route::Main);
        app.showScene(u"logged-in"_s);
        app.click(app.items(u"ActionRow"_s).first());
        QTRY_COMPARE(app.route(), Route::SelectLocation);
    }

    void showsTheAddresses() {
        AppForTests app(u"connected-with-features"_s);
        const auto place = *app.session.connection.place();
        app.click(u"Connection details"_s);
        QTRY_COMPARE(app.route(), Route::ConnectionDetails);
        QVERIFY(app.has(u"In: "_s +
                        app.session.connection.state().relay->obfuscation->endpoint.address +
                        u" UDP"_s));
        QVERIFY(app.has(u"Out IPv4: "_s + place.ipv4));
        const auto before = app.items(u"ValueRow"_s);
        QCOMPARE(before.size(), 3);
        const qreal height = before.first()->height();
        app.showScene(u"logged-in"_s);
        QVERIFY(app.has(u"In: "_s));
        QVERIFY(app.has(u"Out IPv4: "_s));
        QCOMPARE(app.items(u"ValueRow"_s), before);
        QCOMPARE(before.first()->height(), height);
    }

    void saysWhenNoFeatureIsActive() {
        AppForTests app(u"connected-without-features"_s);
        QCOMPARE(app.description(u"Active features"_s), u"None"_s);
        app.click(u"Active features"_s);
        QTRY_COMPARE(app.route(), Route::ActiveFeatures);
        QCOMPARE(rows(app), QStringList{u"None"_s});
        QVERIFY(!app.isEnabled(u"None"_s));
    }

    void listsTheActiveFeatures() {
        AppForTests app(u"connected-with-all-features"_s);
        const QStringList all{u"DAITA"_s,
                              u"Quantum resistance"_s,
                              u"Multihop"_s,
                              u"Automatic multihop"_s,
                              u"Split tunneling"_s,
                              u"Lockdown mode"_s,
                              u"UDP-over-TCP"_s,
                              u"Shadowsocks"_s,
                              u"QUIC"_s,
                              u"LWO"_s,
                              u"WireGuard port"_s,
                              u"Local network sharing"_s,
                              u"DNS content blockers"_s,
                              u"Custom DNS"_s,
                              u"Server IP override"_s,
                              u"MTU"_s};
        QCOMPARE(app.description(u"Active features"_s), all.join(u", "));
        app.click(u"Active features"_s);
        QTRY_COMPARE(app.route(), Route::ActiveFeatures);
        QCOMPARE(rows(app), all);
    }

    void keepsTheRowsWhenMullvadStops() {
        AppForTests app(u"connected-with-features"_s);
        app.click(u"Active features"_s);
        QTRY_COMPARE(app.route(), Route::ActiveFeatures);
        const auto before = rows(app);
        const auto items = app.items(u"ActionRow"_s);
        QVERIFY(before.contains(u"DAITA"_s) && app.isEnabled(u"DAITA"_s));
        app.showScene(u"logged-in"_s);
        QCOMPARE(rows(app), before);
        QCOMPARE(app.items(u"ActionRow"_s), items);
        for (const auto &name : before)
            QVERIFY(!app.isEnabled(name));
        app.showScene(u"connected-with-all-features"_s);
        QVERIFY(app.isEnabled(u"DAITA"_s));
        QCOMPARE(rows(app).first(before.size()), before);
        QCOMPARE(rows(app).size(), 16);
    }

    void opensTheSettingOfEachFeature() {
        const QList<std::pair<QString, Route>> settings{
            {u"DAITA"_s, Route::DaitaSettings},
            {u"Quantum resistance"_s, Route::VpnSettings},
            {u"Multihop"_s, Route::MultihopSettings},
            {u"Automatic multihop"_s, Route::MultihopSettings},
            {u"Split tunneling"_s, Route::SplitTunneling},
            {u"Lockdown mode"_s, Route::AutoConnect},
            {u"UDP-over-TCP"_s, Route::AntiCensorship},
            {u"Shadowsocks"_s, Route::AntiCensorship},
            {u"QUIC"_s, Route::AntiCensorship},
            {u"LWO"_s, Route::AntiCensorship},
            {u"WireGuard port"_s, Route::AntiCensorship},
            {u"Local network sharing"_s, Route::LocalNetworkSharing},
            {u"DNS content blockers"_s, Route::VpnSettings},
            {u"Custom DNS"_s, Route::VpnSettings},
            {u"Server IP override"_s, Route::SettingsImport},
            {u"MTU"_s, Route::VpnSettings},
        };
        AppForTests app(u"connected-with-all-features"_s);
        app.click(u"Active features"_s);
        QTRY_COMPARE(app.route(), Route::ActiveFeatures);
        for (const auto &[name, route] : settings) {
            QTRY_COMPARE(app.items(u"Page"_s).size(), 1);
            app.control(name)->forceActiveFocus();
            app.press(Qt::Key_Return);
            QTRY_VERIFY2(app.route() == route, qPrintable(name));
            QVERIFY(app.session.navigation.shown().arguments.contains(u"row"_s));
            app.press(Qt::Key_Escape);
            QTRY_COMPARE(app.route(), Route::ActiveFeatures);
        }
    }
};

QTEST_MAIN(MainPageTest)
#include "tst_main-page.moc"
