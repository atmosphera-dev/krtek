// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/connection-status.h"

namespace krtek::home {
namespace {

bool isNeutralWait(Status status) {
    return status == Status::Paused || status == Status::WaitingForNetwork;
}

// The status that decides whose name is shown.
Status namedStatus(Status mullvad, Status wireGuard) {
    if (mullvad == Status::Blocked)
        return Status::Blocked;
    if (mullvad == Status::Connecting || wireGuard == Status::Connecting)
        return Status::Connecting;
    return Status::Connected;
}

enum class MullvadLook { Off, Connected, Frozen };
enum class WireGuardLook { Off, Connected, Error };

// While something connects, the mole shows the way from "off" to "connected".
MullvadLook mullvadLook(Status status, bool connectingCounts) {
    switch (status) {
    case Status::Connected:
        return MullvadLook::Connected;
    case Status::Connecting:
        return connectingCounts ? MullvadLook::Connected : MullvadLook::Off;
    case Status::Blocking:
    case Status::Blocked:
    case Status::Error:
        return MullvadLook::Frozen;
    default:
        return MullvadLook::Off;
    }
}

WireGuardLook wireGuardLook(Status status, bool connectingCounts) {
    switch (status) {
    case Status::Connected:
        return WireGuardLook::Connected;
    case Status::Connecting:
        return connectingCounts ? WireGuardLook::Connected : WireGuardLook::Off;
    case Status::Error:
    case Status::WaitingForMullvad:
        return WireGuardLook::Error;
    default:
        return WireGuardLook::Off;
    }
}

mascot::Picture pictureOf(MullvadLook mullvad, WireGuardLook wireGuard) {
    using enum mascot::Picture;
    constexpr mascot::Picture pictures[3][3] = {
        {Disconnected, WireGuard, WireGuardError},
        {Mullvad, Both, MullvadWireGuardError},
        {Frozen, FrozenWireGuard, FrozenWireGuardError},
    };
    return pictures[static_cast<int>(mullvad)][static_cast<int>(wireGuard)];
}

} // namespace

Status mullvadStatus(const tunnel::State &state) {
    switch (state.phase) {
    case tunnel::Phase::Connected:
        return Status::Connected;
    case tunnel::Phase::Connecting:
        return Status::Connecting;
    case tunnel::Phase::Disconnecting:
        switch (state.afterDisconnect) {
        case tunnel::AfterDisconnect::Block:
            return Status::Blocking;
        case tunnel::AfterDisconnect::Reconnect:
            return Status::Connecting;
        case tunnel::AfterDisconnect::Nothing:
        case tunnel::AfterDisconnect::Unknown:
            return Status::Disconnecting;
        }
        break;
    case tunnel::Phase::Error:
        return state.error.blockingError ? Status::Error : Status::Blocked;
    case tunnel::Phase::Disconnected:
    case tunnel::Phase::Unknown: // never shown, see TunnelPrediction
        return Status::Disconnected;
    }
    Q_UNREACHABLE_RETURN(Status::Disconnected);
}

Status wireGuardStatus(bool enabled, std::optional<networks::TunnelPhase> phase, bool unprotected) {
    // A tunnel that was just switched off can still report what it did last.
    if (!enabled)
        return Status::Disconnected;
    if (unprotected)
        return Status::Unprotected;
    switch (phase.value_or(networks::TunnelPhase::Inactive)) {
    case networks::TunnelPhase::Inactive:
        return Status::Disconnected;
    case networks::TunnelPhase::Connecting:
        return Status::Connecting;
    case networks::TunnelPhase::Connected:
        return Status::Connected;
    case networks::TunnelPhase::KeysUnavailable:
    case networks::TunnelPhase::Failed:
        return Status::Error;
    case networks::TunnelPhase::WaitingForMullvad:
        return Status::WaitingForMullvad;
    case networks::TunnelPhase::WaitingForNetwork:
        return Status::WaitingForNetwork;
    case networks::TunnelPhase::Paused:
        return Status::Paused;
    }
    Q_UNREACHABLE_RETURN(Status::Disconnected);
}

Status headline(Status mullvad, Status wireGuard, bool unprotected) {
    if (unprotected && mullvad == Status::Disconnected)
        return Status::Unprotected;
    if (mullvad == Status::Blocked)
        return mullvad;
    if (mullvad == Status::Connecting || wireGuard == Status::Connecting)
        return Status::Connecting;
    if (mullvad == Status::Connected || wireGuard == Status::Connected)
        return Status::Connected;
    if (mullvad == Status::Disconnected && isNeutralWait(wireGuard))
        return wireGuard;
    return mullvad;
}

Names connectionNames(Status mullvad, Status wireGuard) {
    const Status named = namedStatus(mullvad, wireGuard);
    if (mullvad == named && wireGuard == named)
        return Names::Both;
    if (mullvad == named)
        return Names::Mullvad;
    if (wireGuard == named || (mullvad == Status::Disconnected && isNeutralWait(wireGuard)))
        return Names::WireGuard;
    return Names::Nothing;
}

Lockdown lockdownOf(const tunnel::State &state, std::optional<bool> isOn, bool isSettled) {
    if (!isOn)
        return Lockdown::Unknown;
    if (!*isOn)
        return Lockdown::Off;
    if (state.phase != tunnel::Phase::Disconnected || state.lockedDown)
        return Lockdown::Blocks;
    return isSettled ? Lockdown::Missing : Lockdown::Changing;
}

TrafficNote trafficNote(Status mullvad, Status wireGuard, Lockdown lockdown) {
    if (mullvad != Status::Disconnected)
        return TrafficNote::Nothing;
    if (lockdown == Lockdown::Missing)
        return TrafficNote::LockdownMissing;
    if (wireGuard != Status::Connected)
        return TrafficNote::Nothing;
    if (lockdown == Lockdown::Blocks)
        return TrafficNote::Lockdown;
    return lockdown == Lockdown::Off ? TrafficNote::Direct : TrafficNote::Nothing;
}

Tone toneOf(Status status) {
    switch (status) {
    case Status::Connected:
        return Tone::Positive;
    case Status::Connecting:
        return Tone::Neutral;
    case Status::WaitingForNetwork:
        return Tone::Muted;
    case Status::Paused:
        return Tone::Paused;
    default:
        return Tone::Negative;
    }
}

mascot::State mascotFor(Status mullvad, Status wireGuard) {
    return {.established = pictureOf(mullvadLook(mullvad, false), wireGuardLook(wireGuard, false)),
            .destination = pictureOf(mullvadLook(mullvad, true), wireGuardLook(wireGuard, true))};
}

} // namespace krtek::home
