// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/home/main-rows.spec.ts, wireguard-summary.spec.ts and mullvad-access.spec.ts.
#include "home/active-features.h"
#include "home/main-page.h"
#include "home/mullvad-rows.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::home;
using enum krtek::home::Status;

namespace {

const auto allAccess = {Access::Ready, Access::LoggedOut, Access::OutOfTime, Access::DeviceRemoved};

MullvadSwitch on() {
    return {.on = true, .action = SwitchAction::Disconnect};
}

MainPageInput connectedInput() {
    const tunnel::Location place{.country = u"Canada"_s,
                                 .city = u"Vancouver"_s,
                                 .hostname = u"ca-van-wg-202"_s,
                                 .entryHostname = u"se-got-wg-001"_s};
    MainPageInput input;
    input.state = {.known = true, .mullvad = Connected, .access = Access::Ready};
    input.tunnel = {.phase = tunnel::Phase::Connected,
                    .features = {tunnel::Feature::Multihop, tunnel::Feature::Daita}};
    input.place = place;
    input.settings.relay =
        settings::RelayChoice{.location = relays::LocationId{.country = u"ca"_s}};
    input.countries = {{.name = u"Canada"_s, .code = u"ca"_s}};
    return input;
}

} // namespace

class MainPageTest : public QObject {
    Q_OBJECT

private slots:
    void followsTheLogin() {
        QCOMPARE(mullvadAccess(account::Login::LoggedOut, false), Access::LoggedOut);
        QCOMPARE(mullvadAccess(account::Login::LoggedOut, true), Access::LoggedOut);
        QCOMPARE(mullvadAccess(account::Login::Unknown, false), Access::LoggedOut);
        QCOMPARE(mullvadAccess(account::Login::Revoked, false), Access::DeviceRemoved);
        QCOMPARE(mullvadAccess(account::Login::LoggedIn, true), Access::OutOfTime);
        QCOMPARE(mullvadAccess(account::Login::LoggedIn, false), Access::Ready);
    }

    void switchesLikeAndroidWithAnAccountThatHasTime() {
        for (const auto status : {Connected, Connecting, Blocked, Blocking, Disconnecting, Error})
            QCOMPARE(mullvadSwitch(status, Access::Ready), on());
        QCOMPARE(mullvadSwitch(Disconnected, Access::Ready),
                 (MullvadSwitch{.on = false, .action = SwitchAction::Connect}));
    }

    void neverConnectsWithoutAnAccountButAlwaysSwitchesOff() {
        for (const auto access : {Access::LoggedOut, Access::OutOfTime, Access::DeviceRemoved}) {
            QCOMPARE(mullvadSwitch(Disconnected, access), MullvadSwitch());
            QCOMPARE(mullvadSwitch(Blocked, access), on());
            QCOMPARE(mullvadSwitch(Connected, access), on());
        }
    }

    void namesTheProblemOfTheAccountOnlyWhileMullvadIsOff() {
        QCOMPARE(accountProblem(Disconnected, Access::OutOfTime), AccountProblem::OutOfTime);
        QCOMPARE(accountProblem(Disconnected, Access::DeviceRemoved),
                 AccountProblem::DeviceRemoved);
        QCOMPARE(accountProblem(Disconnected, Access::LoggedOut), AccountProblem::Nothing);
        QCOMPARE(accountProblem(Blocked, Access::OutOfTime), AccountProblem::Nothing);
    }

    void showsLogInOnlyWhenLoggedOut() {
        for (const auto access : allAccess) {
            QCOMPARE(showsLogIn(access), access == Access::LoggedOut);
            QCOMPARE(canOpenLocationRow(access),
                     access == Access::Ready || access == Access::LoggedOut);
        }
    }

    void hasALiveConnectionOnlyWhileConnectingOrConnected() {
        QVERIFY(hasLiveConnection(Connected) && hasLiveConnection(Connecting));
        QVERIFY(!hasLiveConnection(Blocked) && !hasLiveConnection(Disconnected) &&
                !hasLiveConnection(Disconnecting));
    }

    void showsWhereMullvadGoes() {
        const Catalog catalog;
        const auto page = mainPage(connectedInput(), catalog);
        QCOMPARE(page.mullvadStatus, u"Connected"_s);
        QCOMPARE(page.mullvadTone, Tone::Positive);
        QCOMPARE(page.locationTitle, u"Canada, Vancouver"_s);
        QCOMPARE(page.locationSubtitle, u"ca-van-wg-202 via se-got-wg-001"_s);
        QCOMPARE(page.locationValue, QString());
        QCOMPARE(page.locationName, u"Select location. Current location is Canada, Vancouver"_s);
        QCOMPARE(page.features, u"DAITA, Multihop"_s);
        QVERIFY(page.isLive && page.mullvadOn && page.canSwitchMullvad && page.canOpenLocation);
    }

    void showsTheSelectedLocationWithoutAConnection() {
        const Catalog catalog;
        auto input = connectedInput();
        input.state.mullvad = Disconnected;
        auto page = mainPage(input, catalog);
        QCOMPARE(page.locationTitle, u"Location"_s);
        QCOMPARE(page.locationValue, u"Canada"_s);
        QCOMPARE(page.locationSubtitle, QString());
        QCOMPARE(page.features, QString());
        QVERIFY(!page.isLive);
        // The place of the server can still be unknown on the way.
        input.state.mullvad = Connecting;
        input.place.reset();
        input.tunnel.features.clear();
        page = mainPage(input, catalog);
        QCOMPARE(page.locationTitle, u"Location"_s);
        QCOMPARE(page.features, u"None"_s);
        input.state = {.known = true, .access = Access::OutOfTime};
        page = mainPage(input, catalog);
        QCOMPARE(page.mullvadStatus, u"Out of time"_s);
        QVERIFY(!page.canSwitchMullvad && !page.canOpenLocation && !page.showsLogIn);
    }

    void showsTheWireGuardTunnel() {
        const Catalog catalog;
        MainPageInput input;
        QVERIFY(!mainPage(input, catalog).hasTunnel);
        input.wireGuard =
            networks::Tunnel{.enabled = true, .routedRanges = {u"10.0.0.0/24"_s, u"10.9.0.0/16"_s}};
        input.canSwitchWireGuard = true;
        input.state.wireGuard = Connected;
        auto page = mainPage(input, catalog);
        QVERIFY(page.hasTunnel && page.wireGuardOn && page.canSwitchWireGuard);
        QCOMPARE(page.routedRanges, u"10.0.0.0/24, 10.9.0.0/16"_s);
        QCOMPARE(page.wireGuardStatus, u"Connected"_s);
        input.wireGuardStatus = networks::TunnelStatus{.phase = networks::TunnelPhase::Paused,
                                                       .pauseReason = networks::PauseReason::Wifi,
                                                       .pauseMatch = u"427572726f77"_s};
        input.state.wireGuard = Paused;
        page = mainPage(input, catalog);
        QCOMPARE(page.wireGuardStatus, u"Paused on Burrow"_s);
        QCOMPARE(page.wireGuardTone, Tone::Paused);
        // The switch is off, but the service has not reported yet.
        input.state.wireGuard = Disconnected;
        QCOMPARE(mainPage(input, catalog).wireGuardStatus, u"Disconnected"_s);
        input.state.wireGuard = Paused;
        input.wireGuardStatus.reset();
        QCOMPARE(mainPage(input, catalog).wireGuardStatus, u"Paused"_s);
    }

    void sortsFeaturesByPriority() {
        using enum tunnel::Feature;
        QCOMPARE(sortFeatures({Udp2Tcp, Unknown, Daita, QuantumResistance}),
                 (QList{Daita, QuantumResistance, Udp2Tcp}));
    }

    void keepsEveryRowInPlaceWhenFeaturesGoAway() {
        using enum tunnel::Feature;
        const auto rows = updateFeatureRows({}, {QuantumResistance, Daita});
        QCOMPARE(rows, (QList<FeatureRow>{{Daita, true}, {QuantumResistance, true}}));
        QCOMPARE(updateFeatureRows(rows, {}),
                 (QList<FeatureRow>{{Daita, false}, {QuantumResistance, false}}));
    }

    void addsNewFeaturesAtTheEnd() {
        using enum tunnel::Feature;
        const auto rows = updateFeatureRows({}, {Udp2Tcp});
        QCOMPARE(updateFeatureRows(rows, {Multihop, Daita}),
                 (QList<FeatureRow>{{Udp2Tcp, false}, {Daita, true}, {Multihop, true}}));
    }

    void everyFeatureHasANameAndASetting() {
        const Catalog catalog;
        const auto features = QMetaEnum::fromType<tunnel::Feature>();
        for (int i = 0; i < features.keyCount(); ++i) {
            const auto feature = static_cast<tunnel::Feature>(features.value(i));
            if (feature == tunnel::Feature::Unknown)
                continue;
            QVERIFY2(!featureName(feature, catalog).isEmpty(), features.key(i));
            QVERIFY2(settingOf(feature).route != Route::Settings, features.key(i));
        }
        QCOMPARE(featureName(tunnel::Feature::WireGuardPort, catalog), u"WireGuard port"_s);
        QCOMPARE(settingOf(tunnel::Feature::DnsContentBlockers).section, u"dns-blocker-setting"_s);
    }
};

QTEST_APPLESS_MAIN(MainPageTest)
#include "tst_main-page.moc"
