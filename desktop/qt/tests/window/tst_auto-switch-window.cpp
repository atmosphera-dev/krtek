// SPDX-License-Identifier: GPL-3.0-or-later
// "Auto-switch WireGuard" as the user sees it. From test/e2e/mocked/wireguard.
#include "network-app.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;
using networks::ConditionMode;

namespace {

const QStringList toConditions{u"Routed ranges"_s, u"Auto-switch conditions"_s};
const QString enable = u"Enable conditional switching"_s;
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

const networks::Conditions &stored(const NetworkApp &app) {
    return app.policy().tunnels.first().conditions;
}

} // namespace

class AutoSwitchWindowTest : public QObject {
    Q_OBJECT

private slots:
    void savesChangedConditions() {
        NetworkApp app(u"tunnel-connected"_s);
        connectedOn(app, wifi(u"Burrow"_s));
        app.open(toConditions);
        QVERIFY(!app.onPage(wifiField)->isEnabled());
        QVERIFY(!app.onPage(onlyOnMatching)->isEnabled());

        app.push(enable);
        QCOMPARE(app.errorText(), u"Add a Wi-Fi name or IP range."_s);
        app.enter(wifiField, u"Shed"_s);
        QCOMPARE(app.errorText(), u"Add or clear the pending entry before saving."_s);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        app.press(Qt::Key_Return);
        QVERIFY(app.onPage(u"Remove Shed"_s)->isVisible());
        QCOMPARE(app.focusName(), wifiField);
        app.push(u"Add current Wi-Fi (Burrow)"_s);
        app.push(u"Add current subnet (192.168.1.0/24)"_s);
        QVERIFY(app.pageText().contains(u"Currently on Burrow (192.168.1.23/24)"_s));
        QVERIFY(app.pageText().contains(u"After saving: WireGuard will pause"_s));
        app.push(onlyOnMatching);
        QVERIFY(app.isOn(onlyOnMatching));
        QVERIFY(app.pageText().contains(u"After saving: WireGuard will connect"_s));
        app.push(enable);
        QVERIFY(!app.pageText().contains(u"After saving"_s));
        app.push(enable);
        app.push(u"Remove Shed"_s);
        QCOMPARE(app.focusName(), wifiField);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_VERIFY(!app.description(u"Auto-switch conditions"_s).startsWith(u"Off"_s));
        QCOMPARE(stored(app), (networks::Conditions{.enabled = true,
                                                    .mode = ConditionMode::ConnectOnlyOnMatch,
                                                    .wifiNames = {u"427572726f77"_s},
                                                    .ranges = {u"192.168.1.0/24"_s}}));
    }

    void asksBeforeItReplacesOtherConditions() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(u"Remove Burrow"_s);
        app.enter(rangeField, u"172.16.0.0/16"_s);
        app.press(Qt::Key_Return);
        auto tunnel =
            app.service.control(u"settings"_s)[u"local_network_access"_s][u"home_tunnels"_s][0]
                .toObject();
        auto conditions = tunnel[u"conditions"_s].toObject();
        conditions[u"mode"_s] = u"CONNECT_ONLY_ON_MATCH"_s;
        tunnel[u"conditions"_s] = conditions;
        app.changePolicy({{u"home_tunnels"_s, QJsonArray{tunnel}}});
        app.push(u"Save"_s);
        QTRY_VERIFY(app.errorText().startsWith(u"This was also changed somewhere else."_s));
        QVERIFY(!app.pageText().contains(u"\nBurrow\n"_s));
        QCOMPARE(app.route(), Route::WireGuardAutoSwitch);
        app.push(u"Save"_s);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
        QTRY_COMPARE(stored(app).mode, ConditionMode::PauseOnMatch);
        QCOMPARE(stored(app).ranges, QStringList{u"172.16.0.0/16"_s});
        QVERIFY(stored(app).wifiNames.isEmpty());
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

    void letsTypedTextBeClearedWhileItIsOff() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.enter(wifiField, u"Shed"_s);
        app.push(enable);
        QVERIFY(!app.onPage(u"Save"_s)->isEnabled());
        QVERIFY(app.onPage(wifiField)->isEnabled());
        // Enter adds nothing while it is off.
        app.push(wifiField);
        app.press(Qt::Key_Return);
        QCOMPARE(app.valueOf(wifiField), u"Shed"_s);
        app.enter(wifiField, {});
        QCOMPARE(app.valueOf(wifiField), QString());
        QVERIFY(!app.onPage(wifiField)->isEnabled());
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
        QVERIFY(app.onPage(u"Remove 192.168.1.0/24"_s)->isVisible());
        QVERIFY(!app.onPage(add)->isEnabled());
    }

    void saysWhatIsWrongWithAnEntry() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.enter(rangeField, u"nonsense"_s);
        app.push(u"Add"_s, 2);
        QVERIFY(!app.errorText().isEmpty());
        QCOMPARE(app.valueOf(rangeField), u"nonsense"_s);
        app.enter(rangeField, u"172.16.5.9/16"_s);
        app.press(Qt::Key_Return);
        QVERIFY(app.onPage(u"Remove 172.16.0.0/16"_s)->isVisible());
        QCOMPARE(app.valueOf(rangeField), QString());
    }

    void locksEverythingWhileItSaves() {
        NetworkApp app(u"tunnel-paused"_s);
        app.open(toConditions);
        app.push(onlyOnMatching);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        app.push(u"Save"_s);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        for (const auto &name : {enable, onlyOnMatching, u"Remove Burrow"_s, wifiField, rangeField})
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
        QVERIFY(app.tabTo(rangeField));
        app.type(u"10.20.0.0/24"_s);
        app.press(Qt::Key_Return);
        go(u"Save"_s, Qt::Key_Return);
        QTRY_COMPARE(app.route(), Route::WireGuardSettings);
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
