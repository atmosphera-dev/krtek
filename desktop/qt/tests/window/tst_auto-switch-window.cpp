// SPDX-License-Identifier: GPL-3.0-or-later
// "Auto-switch WireGuard" as the user sees it. From test/e2e/mocked/wireguard.
#include "network-app.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;
using networks::ConditionGroup;
using networks::ConditionMode;
using networks::GroupNetwork;
using networks::WifiName;

namespace {

const QStringList toConditions{u"Routed ranges"_s, u"Auto-switch conditions"_s};
const QString enable = u"Enable conditional switching"_s;
const QString networkField = u"Network"_s;
const QString wifiField = u"Wi-Fi name"_s;
const QString rangeField = u"IP range"_s;
const QString onlyOnMatching = u"Connect only on matching networks"_s;

QJsonObject wifi(const QString &name, const QString &address = u"192.168.1.23/24"_s) {
    return {{u"transport"_s, u"WIFI"_s},
            {u"ssid_hex"_s, QString::fromLatin1(name.toUtf8().toHex())},
            {u"addresses"_s, QJsonArray{address}}};
}

const QJsonObject cable{{u"transport"_s, u"ETHERNET"_s},
                        {u"addresses"_s, QJsonArray{u"192.168.1.40/24"_s}}};

void connectedOn(NetworkApp &app, const QJsonObject &network) {
    app.sendStatus(u"home_tunnel_status"_s,
                   {{u"last_handshake_unix_seconds"_s, QDateTime::currentSecsSinceEpoch()},
                    {u"network"_s, network}});
}

const WifiName shed = u"53686564"_s;

// Chooses the network of a group, with the mouse.
void choose(NetworkApp &app, int group, const QString &network) {
    app.push(networkField, group);
    app.choose(network);
}

// What is said about blocked ranges.
QString toldAsBlocked(AppForTests &app) {
    return app.items(u"SteadyText"_s).first()->property("spokenText").toString();
}

const networks::Conditions &stored(const NetworkApp &app) {
    return app.policy().tunnels.first().conditions;
}

} // namespace

class AutoSwitchWindowTest : public QObject {
    Q_OBJECT

private slots:
    void savesGroups() {
        NetworkApp app(u"tunnel-connected"_s);
        connectedOn(app, wifi(u"Burrow"_s));
        app.open(toConditions);
        QVERIFY(!app.onPage(u"Add group"_s)->isEnabled());
        QVERIFY(!app.onPage(onlyOnMatching)->isEnabled());

        app.push(enable);
        QCOMPARE(app.errorText(), u"Add a group."_s);
        app.push(u"Add group"_s);
        QCOMPARE(app.focusName(), networkField);
        QCOMPARE(app.errorText(), u"Choose a network or enter an IP range for each group."_s);
        QVERIFY(!app.has(wifiField, QAccessible::EditableText));
        choose(app, 1, wifiField);
        app.enter(wifiField, u"Shed"_s);
        app.enter(rangeField, u"192.168.0.0/16"_s);
        QCOMPARE(app.errorText(), QString());
        QVERIFY(!app.pageText().contains(u"Matches now"_s));
        app.push(u"Add current Wi-Fi (Burrow)"_s);
        QVERIFY(app.pageText().contains(u"\nor\n"_s));
        QCOMPARE(app.valueOf(wifiField, 2), u"Burrow"_s);
        QVERIFY(app.pageText().contains(u"Matches now"_s));
        QVERIFY(app.pageText().contains(u"Currently on Burrow (192.168.1.23/24)"_s));
        QVERIFY(app.pageText().contains(u"After saving: WireGuard will pause"_s));
        app.push(onlyOnMatching);
        QVERIFY(app.isOn(onlyOnMatching));
        QVERIFY(app.pageText().contains(u"After saving: WireGuard will connect"_s));
        app.push(enable);
        QVERIFY(!app.pageText().contains(u"After saving"_s));
        app.push(enable);
        app.push(u"Add current subnet (192.168.1.0/24)"_s);
        choose(app, 3, u"Ethernet"_s);
        app.push(u"Remove Group 2"_s);
        QCOMPARE(app.focusName(), u"Remove Group 2"_s);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_VERIFY(!app.description(u"Auto-switch conditions"_s).startsWith(u"Off"_s));
        QCOMPARE(
            stored(app),
            (networks::Conditions{
                .enabled = true,
                .mode = ConditionMode::ConnectOnlyOnMatch,
                .groups = {
                    {.network = GroupNetwork::Wifi, .wifiName = shed, .range = u"192.168.0.0/16"_s},
                    {.network = GroupNetwork::Ethernet, .range = u"192.168.1.0/24"_s}}}));
    }

    // Names and ranges from before there were groups, each in one of its own.
    void showsOldSettingsAsGroups() {
        NetworkApp app(u"tunnel-with-conditions"_s);
        app.open(toConditions);
        QCOMPARE(app.valueOf(wifiField, 1), u"Burrow"_s);
        QCOMPARE(app.valueOf(rangeField, 1), QString());
        QCOMPARE(app.valueOf(rangeField, 2), u"172.16.0.0/16"_s);
        QCOMPARE(app.description(networkField), wifiField);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        QCOMPARE(app.errorText(), QString());
    }

    void saysWhatPausesItAtHome() {
        NetworkApp app(u"tunnel-paused-on-ethernet"_s);
        app.open({u"Routed ranges"_s});
        const QString pause = u"Paused on Ethernet, 192.168.0.0/16"_s;
        const QString direct = u"Traffic to these ranges goes directly over this network, not "
                               "through WireGuard."_s;
        QVERIFY(app.pageText().contains(pause));
        QVERIFY(app.pageText().contains(direct));
        // Switched off, home stays reachable too.
        app.push(u"Use WireGuard tunnel"_s);
        QTRY_VERIFY(!app.pageText().contains(pause));
        QVERIFY(app.pageText().contains(direct));
        app.open({u"Auto-switch conditions"_s});
        QCOMPARE(app.pageText().count(u"Matches now"_s), 1);
    }

    // Something else than elsewhere. The buttons below it stay where they are.
    void saysWhatStaysBlockedAtHome() {
        NetworkApp app(u"tunnel-saved"_s);
        auto tunnel =
            app.service.control(u"settings"_s)[u"local_network_access"_s][u"home_tunnels"_s][0]
                .toObject();
        tunnel[u"routed_prefixes"_s] = QJsonArray{u"10.8.0.0/16"_s, u"8.8.8.0/24"_s};
        app.changePolicy({{u"home_tunnels"_s, QJsonArray{tunnel}}});
        app.open({u"Routed ranges"_s});
        QVERIFY(toldAsBlocked(app).startsWith(u"Not in the Allowed IPs of the tunnel"_s));
        const auto expected = app.positions();
        app.sendStatus(u"local_network_status"_s,
                       {{u"observer_available"_s, true},
                        {u"forwarding"_s, u"OFF"_s},
                        {u"current_wifi"_s, QJsonObject{{u"unknown"_s, u"NOT_ON_WIFI"_s}}},
                        {u"ranges_direct"_s, true}});
        QTRY_COMPARE(toldAsBlocked(app), u"Public addresses stay blocked: 8.8.8.0/24"_s);
        QCOMPARE(app.positions(), expected);
    }

    void removesTheLastGroup() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(u"Remove Group 1"_s);
        QCOMPARE(app.focusName(), u"Add group"_s);
        QCOMPARE(app.errorText(), u"Add a group."_s);
        app.push(enable);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_COMPARE(stored(app), networks::Conditions());
    }

    void asksBeforeItReplacesOtherConditions() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        choose(app, 1, u"Any network"_s);
        app.enter(rangeField, u"172.16.0.0/16"_s);
        auto tunnel =
            app.service.control(u"settings"_s)[u"local_network_access"_s][u"home_tunnels"_s][0]
                .toObject();
        auto conditions = tunnel[u"conditions"_s].toObject();
        conditions[u"mode"_s] = u"CONNECT_ONLY_ON_MATCH"_s;
        tunnel[u"conditions"_s] = conditions;
        app.changePolicy({{u"home_tunnels"_s, QJsonArray{tunnel}}});
        app.push(u"Save"_s);
        QTRY_VERIFY(app.errorText().startsWith(u"This was also changed somewhere else."_s));
        QCOMPARE(app.valueOf(rangeField), u"172.16.0.0/16"_s);
        QCOMPARE(app.route(), Route::WireGuardAutoSwitch);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_COMPARE(stored(app).mode, ConditionMode::PauseOnMatch);
        const ConditionGroup replaced{.range = u"172.16.0.0/16"_s};
        QCOMPARE(stored(app).groups, QList{replaced});
    }

    void keepsWhatIsTypedWhileTheServiceIsGone() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(u"Add group"_s);
        app.enter(rangeField, u"10.4."_s, 2);
        app.service.control(u"end_streams"_s);
        QTRY_VERIFY(app.session.service.contact() != service::ServiceState::Contact::Connected);
        QTRY_COMPARE_WITH_TIMEOUT(app.session.service.contact(),
                                  service::ServiceState::Contact::Connected, 20'000);
        QTRY_COMPARE(app.route(), Route::WireGuardAutoSwitch);
        QCOMPARE(app.valueOf(rangeField, 2), u"10.4."_s);
        app.enter(rangeField, u"10.4.0.0/16"_s, 2);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_COMPARE(stored(app).groups.size(), 2);
    }

    // It is asked for only when it counts, and comes back as it was typed.
    void asksForTheNameOnlyOfAWifi() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.enter(wifiField, QString(40, u'x'));
        QCOMPARE(app.errorText(), u"Enter a Wi-Fi name of 1 to 32 bytes."_s);
        for (const auto &network : {u"Ethernet"_s, u"Any Wi-Fi"_s}) {
            choose(app, 1, network);
            QCOMPARE(app.focusName(), networkField);
            QVERIFY(!app.has(wifiField, QAccessible::EditableText));
            QCOMPARE(app.errorText(), QString());
            app.press(Qt::Key_Tab);
            QCOMPARE(app.focusName(), rangeField);
            choose(app, 1, wifiField);
            QCOMPARE(app.focusName(), networkField);
            QCOMPARE(app.valueOf(wifiField), QString(40, u'x'));
            QCOMPARE(app.errorText(), u"Enter a Wi-Fi name of 1 to 32 bytes."_s);
            app.press(Qt::Key_Tab);
            QCOMPARE(app.focusName(), wifiField);
        }
        // Two that are the same, although a name was typed in one of them.
        choose(app, 1, u"Any Wi-Fi"_s);
        app.push(u"Add group"_s);
        choose(app, 2, u"Any Wi-Fi"_s);
        QCOMPARE(app.errorText(), u"Already added"_s);
        app.push(u"Remove Group 2"_s);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_COMPARE(stored(app).groups, QList{ConditionGroup{.network = GroupNetwork::AnyWifi}});
        app.open({u"Auto-switch conditions"_s});
        choose(app, 1, wifiField);
        QCOMPARE(app.valueOf(wifiField), QString());
    }

    // The row of the name comes and goes below it. A match and a problem have their places from the start.
    void keepsTheNetworkInItsPlaceWhenAGroupChanges() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(u"Add group"_s);
        for (const auto &size : bothSizes) {
            app.resize(size);
            for (const int group : {1, 2}) {
                // Also at the end of the page, where there is nothing below that could move up.
                for (const bool isAtTheEnd : {false, true}) {
                    app.scroll(0);
                    choose(app, group, wifiField);
                    while (isAtTheEnd && app.scrollOn()) {
                    }
                    auto *field = app.onPage(networkField, group);
                    const auto placeOf = [&] {
                        app.window.grabWindow();
                        return field->mapRectToScene(QRectF({}, field->size()));
                    };
                    const auto place = placeOf();
                    // With the keys, because a click of the test would scroll there first.
                    QCOMPARE(app.window.activeFocusItem(), field);
                    QSet<QString> seen;
                    for (const auto key : {Qt::Key_End, Qt::Key_Up, Qt::Key_Up, Qt::Key_Down,
                                           Qt::Key_Home, Qt::Key_End, Qt::Key_Up}) {
                        app.press(key);
                        QCOMPARE(placeOf(), place);
                        seen << field->property("description").toString();
                    }
                    QCOMPARE(seen.size(), 4);
                    QCOMPARE(field->property("description").toString(), wifiField);
                }
            }
        }
    }

    void movesNothingWhenTheNetworkChanges() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        // With all three lines in the box.
        app.push(onlyOnMatching);
        // The names of the two buttons change with the network, and so does how wide they are.
        const auto places = [&app] {
            auto all = app.positions();
            for (auto &place : all)
                place.setWidth(0);
            return all;
        };
        for (const auto &size : bothSizes) {
            app.resize(size);
            app.scroll(0);
            const auto expected = places();
            const QList<std::pair<QString, QJsonObject>> networks{
                {u"Currently on Ethernet (192.168.1.40/24)"_s, cable},
                {u"Currently on Burrow (192.168.1.23/24)"_s, wifi(u"Burrow"_s)},
                {u"(192.168.1.24/24)"_s, wifi(QString(32, u'W'), u"192.168.1.24/24"_s)}};
            for (const auto &[text, network] : networks) {
                connectedOn(app, network);
                QTRY_VERIFY(app.pageText().contains(text));
                QCOMPARE(places(), expected);
                QCOMPARE(app.stickingOut(), QStringList());
            }
            app.sendStatus(u"home_tunnel_status"_s, {{u"waiting_for_network"_s, QJsonObject()}});
            QTRY_VERIFY(app.pageText().contains(u"Waiting for network"_s));
            QCOMPARE(places(), expected);
            // Off, the box has only two lines.
            for (int i = 0; i < 2; ++i) {
                app.push(enable);
                app.scroll(0);
                QCOMPARE(places(), expected);
            }
        }
    }

    void letsAnUnfinishedGroupGoWhileItIsOff() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(u"Add group"_s);
        app.push(enable);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        QVERIFY(!app.onPage(rangeField, 2)->isEnabled());
        QVERIFY(!app.onPage(u"Remove Group 1"_s)->isEnabled());
        app.push(u"Remove Group 2"_s);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_COMPARE(app.description(u"Auto-switch conditions"_s), u"Off"_s);
    }

    void offersTheSubnetOfACable() {
        NetworkApp app(u"tunnel-with-conditions"_s);
        connectedOn(app, cable);
        app.open(toConditions);
        QVERIFY(app.pageText().contains(u"Currently on Ethernet (192.168.1.40/24)"_s));
        QVERIFY(!app.onPage(u"Add current Wi-Fi"_s)->isEnabled());
        const QString add = u"Add current subnet (192.168.1.0/24)"_s;
        app.push(add);
        QCOMPARE(app.valueOf(rangeField, 3), u"192.168.1.0/24"_s);
        QVERIFY(!app.onPage(add)->isEnabled());
    }

    void saysWhatIsWrongWithAGroup() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.enter(rangeField, u"nonsense"_s);
        QCOMPARE(app.errorText(), u"Enter an IP range like 192.168.1.0/24."_s);
        QVERIFY(app.description(rangeField).startsWith(app.errorText()));
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        app.enter(rangeField, {});
        app.enter(wifiField, {});
        QCOMPARE(app.errorText(), u"Enter a Wi-Fi name of 1 to 32 bytes."_s);
        app.enter(wifiField, u"Burrow"_s);
        app.push(u"Add group"_s);
        choose(app, 2, wifiField);
        app.enter(wifiField, u"Burrow"_s, 2);
        QCOMPARE(app.errorText(), u"Already added"_s);
        QCOMPARE(app.pageText().count(u"Already added"_s), 2);
    }

    void hasRoomForSoManyGroups() {
        NetworkApp app(u"tunnel-with-many-groups"_s);
        app.open(toConditions);
        QCOMPARE(app.valueOf(rangeField, 32), u"10.4.31.0/24"_s);
        QVERIFY(!app.onPage(u"Add group"_s)->isEnabled());
        app.push(u"Remove Group 32"_s);
        QCOMPARE(app.focusName(), u"Remove Group 31"_s);
        app.push(u"Add group"_s);
        QCOMPARE(app.focusName(), networkField);
    }

    void locksEverythingWhileItSaves() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(onlyOnMatching);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.push(u"Save"_s);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        for (const auto &name : {enable, onlyOnMatching, u"Remove Group 1"_s, networkField,
                                 wifiField, rangeField, u"Add group"_s})
            QVERIFY2(!app.onPage(name)->isEnabled(), qPrintable(name));
        app.press(Qt::Key_Escape);
        QCOMPARE(app.dialogText(), QString());
        QCOMPARE(app.route(), Route::WireGuardAutoSwitch);
    }

    void isUsedWithoutAMouse() {
        NetworkApp app(u"tunnel-saved"_s);
        const auto go = [&app](const QString &name, Qt::Key key) {
            if (!app.tabTo(name))
                QFAIL(qPrintable(u"Tab never gets to "_s + name));
            app.press(key);
        };
        go(u"Routed ranges"_s, Qt::Key_Return);
        QTRY_COMPARE(app.focusName(), u"WireGuard settings"_s);
        go(u"Auto-switch conditions"_s, Qt::Key_Return);
        QTRY_COMPARE(app.focusName(), u"Auto-switch WireGuard"_s);
        go(enable, Qt::Key_Space);
        go(u"Pause on matching networks"_s, Qt::Key_Down);
        QVERIFY(app.isOn(onlyOnMatching));
        go(u"Add group"_s, Qt::Key_Return);
        QCOMPARE(app.focusName(), networkField);
        // The keys choose without opening the list.
        for (int i = 0; i < 3; ++i)
            app.press(Qt::Key_Down);
        QCOMPARE(app.description(networkField), u"Ethernet"_s);
        // The name of a Wi-Fi network is not asked for.
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), rangeField);
        app.type(u"10.20.0.0/24"_s);
        go(u"Save"_s, Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        const ConditionGroup wired{.network = GroupNetwork::Ethernet, .range = u"10.20.0.0/24"_s};
        QTRY_COMPARE(stored(app).groups, QList{wired});
        QTRY_COMPARE(app.focusName(), u"WireGuard settings"_s);
        go(u"Use WireGuard tunnel"_s, Qt::Key_Space);
        QTRY_VERIFY(app.isOn(u"Use WireGuard tunnel"_s));
    }

    void showsLongNamesInside() {
        NetworkApp app(u"long-names"_s);
        app.open(toConditions);
        for (const auto &size : bothSizes) {
            app.resize(size);
            QCOMPARE(app.stickingOut(), QStringList());
        }
    }
};

QTEST_MAIN(AutoSwitchWindowTest)
#include "tst_auto-switch-window.moc"
