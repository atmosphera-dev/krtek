// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/home/connection-status.spec.ts and mascot.spec.ts, which have the cases of Android's
// MainConnectionStatusTest.kt and MainMascotTest.kt.
#include "home/home-state.h"

#include <QTest>

using namespace krtek;
using namespace krtek::home;
using krtek::mascot::Picture;
using krtek::networks::TunnelPhase;
using enum krtek::home::Status;

namespace {

QList<Status> allStatuses() {
    return {Connected, Connecting,        Disconnected,      Disconnecting, Blocking,   Blocked,
            Error,     WaitingForMullvad, WaitingForNetwork, Paused,        Unprotected};
}

tunnel::State errorState(bool isBlocking) {
    tunnel::State state{.phase = tunnel::Phase::Error};
    state.error.cause = tunnel::ErrorCause::StartTunnelError;
    if (!isBlocking)
        state.error.blockingError = tunnel::FirewallError{tunnel::FirewallErrorKind::Generic};
    return state;
}

} // namespace

class ConnectionStatusTest : public QObject {
    Q_OBJECT

private slots:
    void namesTheBlockedConnectionForErrorsThatBlock() {
        QCOMPARE(mullvadStatus(errorState(true)), Blocked);
        for (const auto wireGuard : {Disconnected, Connecting, Connected}) {
            QCOMPARE(headline(Blocked, wireGuard), Blocked);
            QCOMPARE(connectionNames(Blocked, wireGuard), Names::Mullvad);
        }
        QCOMPARE(mullvadStatus(errorState(false)), Error);
        QCOMPARE(headline(Error, Disconnected), Error);
        QCOMPARE(connectionNames(Error, Disconnected), Names::Nothing);
    }

    void prefersConnectingAndThenConnected() {
        QCOMPARE(headline(Disconnected, Disconnected), Disconnected);
        QCOMPARE(headline(Connecting, Disconnected), Connecting);
        QCOMPARE(headline(Connected, Connecting), Connecting);
        QCOMPARE(headline(Connecting, Connected), Connecting);
        QCOMPARE(headline(Disconnected, Connected), Connected);
        QCOMPARE(headline(Connected, Disconnected), Connected);
        QCOMPARE(headline(Connected, Connected), Connected);
    }

    void namesWhatConnectsBeforeWhatIsConnected() {
        QCOMPARE(connectionNames(Disconnected, Disconnected), Names::Nothing);
        QCOMPARE(connectionNames(Connected, Disconnected), Names::Mullvad);
        QCOMPARE(connectionNames(Disconnected, Connected), Names::WireGuard);
        QCOMPARE(connectionNames(Connected, Connected), Names::Both);
        QCOMPARE(connectionNames(Connecting, Connected), Names::Mullvad);
        QCOMPARE(connectionNames(Connected, Connecting), Names::WireGuard);
        QCOMPARE(connectionNames(Connecting, Connecting), Names::Both);
    }

    void followsWhatComesAfterDisconnecting() {
        tunnel::State state{.phase = tunnel::Phase::Disconnecting};
        state.afterDisconnect = tunnel::AfterDisconnect::Nothing;
        QCOMPARE(mullvadStatus(state), Disconnecting);
        state.afterDisconnect = tunnel::AfterDisconnect::Block;
        QCOMPARE(mullvadStatus(state), Blocking);
        state.afterDisconnect = tunnel::AfterDisconnect::Reconnect;
        QCOMPARE(mullvadStatus(state), Connecting);
    }

    void ignoresTheLastStateOfATunnelThatIsOff() {
        for (const auto phase :
             {TunnelPhase::Connected, TunnelPhase::WaitingForMullvad, TunnelPhase::Paused})
            QCOMPARE(wireGuardStatus(false, phase), Disconnected);
        QCOMPARE(wireGuardStatus(true, TunnelPhase::Connected), Connected);
        QCOMPARE(wireGuardStatus(true, TunnelPhase::Connecting), Connecting);
        QCOMPARE(wireGuardStatus(true, TunnelPhase::Inactive), Disconnected);
        QCOMPARE(wireGuardStatus(true, {}), Disconnected);
        QCOMPARE(wireGuardStatus(true, TunnelPhase::WaitingForNetwork), WaitingForNetwork);
    }

    void waitingChangesNeitherTheHeadlineNorTheNote() {
        const auto waiting = wireGuardStatus(true, TunnelPhase::WaitingForMullvad);
        QCOMPARE(waiting, WaitingForMullvad);
        QCOMPARE(headline(Disconnected, waiting), Disconnected);
        QCOMPARE(connectionNames(Disconnected, waiting), Names::Nothing);
        QCOMPARE(trafficNote(Disconnected, waiting, Lockdown::Off), TrafficNote::Nothing);
        QCOMPARE(trafficNote(Disconnected, waiting, Lockdown::Blocks), TrafficNote::Nothing);
        QCOMPARE(wireGuardStatus(true, TunnelPhase::Failed), Error);
        QCOMPARE(wireGuardStatus(true, TunnelPhase::KeysUnavailable), Error);
    }

    void showsAPauseWithAndWithoutMullvad() {
        const auto paused = wireGuardStatus(true, TunnelPhase::Paused);
        QCOMPARE(paused, Paused);
        QCOMPARE(headline(Disconnected, paused), Paused);
        QCOMPARE(connectionNames(Disconnected, paused), Names::WireGuard);
        QCOMPARE(mascotFor(Disconnected, paused).destination, Picture::Disconnected);
        QCOMPARE(headline(Connected, paused), Connected);
        QCOMPARE(connectionNames(Connected, paused), Names::Mullvad);
        QCOMPARE(mascotFor(Connected, paused).destination, Picture::Mullvad);
        QCOMPARE(headline(Error, paused), Error);
        QCOMPARE(trafficNote(Disconnected, paused, Lockdown::Off), TrafficNote::Nothing);
    }

    void neverCallsUnprotectedRangesAnythingElse() {
        for (const std::optional<TunnelPhase> phase :
             {std::optional(TunnelPhase::Connected), std::optional(TunnelPhase::Connecting),
              std::optional(TunnelPhase::Inactive), std::optional<TunnelPhase>()}) {
            const auto status = wireGuardStatus(true, phase, true);
            QCOMPARE(status, Unprotected);
            QCOMPARE(headline(Disconnected, status, true), Unprotected);
            QCOMPARE(connectionNames(Disconnected, status), Names::Nothing);
            QCOMPARE(trafficNote(Disconnected, status, Lockdown::Off), TrafficNote::Nothing);
            QCOMPARE(mascotFor(Disconnected, status).destination, Picture::Disconnected);
            const auto off = wireGuardStatus(false, phase, true);
            QCOMPARE(off, Disconnected);
            QCOMPARE(headline(Disconnected, off, true), Unprotected);
        }
        QCOMPARE(headline(Connecting, Disconnected, true), Connecting);
        QCOMPARE(headline(Connected, Disconnected, true), Connected);
    }

    void explainsOtherTrafficOnlyForWireGuardAlone() {
        QCOMPARE(trafficNote(Disconnected, Connected, Lockdown::Off), TrafficNote::Direct);
        QCOMPARE(trafficNote(Disconnected, Connected, Lockdown::Blocks), TrafficNote::Lockdown);
        QCOMPARE(trafficNote(Disconnected, Connected, Lockdown::Unknown), TrafficNote::Nothing);
        for (const auto mullvad : {Connected, Connecting, Blocked})
            QCOMPARE(trafficNote(mullvad, Connected, Lockdown::Off), TrafficNote::Nothing);
    }

    void claimsNoBlockOfLockdownModeThatIsNotThere() {
        const tunnel::State off{.phase = tunnel::Phase::Disconnected};
        tunnel::State locked = off;
        locked.lockedDown = true;
        QCOMPARE(lockdownOf(off, {}), Lockdown::Unknown);
        QCOMPARE(lockdownOf(off, false), Lockdown::Off);
        QCOMPARE(lockdownOf(locked, true), Lockdown::Blocks);
        // The setting is saved a moment before the block is there.
        QCOMPARE(lockdownOf(off, true), Lockdown::Unknown);
    }

    // Whatever Mullvad and WireGuard say.
    void neverSaysThatSomethingIsBlockedWhileNothingIs() {
        for (const auto mullvad : allStatuses()) {
            for (const auto wireGuard : allStatuses()) {
                HomeState state{.known = true, .mullvad = mullvad, .wireGuard = wireGuard};
                QCOMPARE(headline(state), headline(mullvad, wireGuard));
                QCOMPARE(connectionNames(state), connectionNames(mullvad, wireGuard));
                QCOMPARE(shownMullvadStatus(state), mullvad);
                QCOMPARE(mascotFor(state), mascotFor(mullvad, wireGuard));
                state.tableProblem = networks::MullvadTableProblem::Refused;
                QCOMPARE(headline(state), Unprotected);
                QCOMPARE(connectionNames(state), Names::Nothing);
                QVERIFY(shownMullvadStatus(state) != Blocked &&
                        shownMullvadStatus(state) != Blocking);
            }
        }
        const HomeState blocked{.mullvad = Blocked,
                                .tableProblem = networks::MullvadTableProblem::OwnedByAnother};
        QCOMPARE(mascotFor(blocked).destination, Picture::Disconnected);
        // What it does is true all the same.
        const HomeState connected{.mullvad = Connected,
                                  .tableProblem = networks::MullvadTableProblem::Refused};
        QCOMPARE(shownMullvadStatus(connected), Connected);
        QCOMPARE(mascotFor(connected).destination, Picture::Mullvad);
    }

    void colorsAPauseDifferently() {
        for (const auto status : allStatuses()) {
            const auto tone = status == Connected           ? Tone::Positive
                              : status == Connecting        ? Tone::Neutral
                              : status == WaitingForNetwork ? Tone::Muted
                              : status == Paused            ? Tone::Paused
                                                            : Tone::Negative;
            QCOMPARE(toneOf(status), tone);
        }
    }

    void picksThePicturesForEveryState() {
        using Row = std::array<Picture, 3>;
        const Row off{Picture::Disconnected, Picture::WireGuard, Picture::WireGuardError};
        const Row on{Picture::Mullvad, Picture::Both, Picture::MullvadWireGuardError};
        const Row frozen{Picture::Frozen, Picture::FrozenWireGuard, Picture::FrozenWireGuardError};
        const auto rows = [&](Status mullvad) -> std::pair<Row, Row> {
            switch (mullvad) {
            case Connecting:
                return {off, on};
            case Connected:
                return {on, on};
            case Blocked:
            case Blocking:
            case Error:
                return {frozen, frozen};
            default:
                return {off, off};
            }
        };
        const auto columns = [](Status wireGuard) -> std::pair<int, int> {
            switch (wireGuard) {
            case Connecting:
                return {0, 1};
            case Connected:
                return {1, 1};
            case Error:
            case WaitingForMullvad:
                return {2, 2};
            default:
                return {0, 0};
            }
        };
        for (const auto mullvad : allStatuses()) {
            for (const auto wireGuard : allStatuses()) {
                const auto [established, destination] = rows(mullvad);
                const auto [from, to] = columns(wireGuard);
                const auto mole = mascotFor(mullvad, wireGuard);
                QCOMPARE(mole.established, established[from]);
                QCOMPARE(mole.destination, destination[to]);
            }
        }
    }
};

QTEST_APPLESS_MAIN(ConnectionStatusTest)
#include "tst_connection-status.moc"
