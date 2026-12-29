// SPDX-License-Identifier: GPL-3.0-or-later
// What the two connections do, in the words of the main page. A port of Android's
// MainConnectionStatus.kt: the same input has to give the same result on every platform.
#pragma once

#include "home/enums.h"
#include "mascot.h"
#include "private-networks/types.h"
#include "tunnel-state.h"

namespace krtek::home {

Status mullvadStatus(const tunnel::State &state);

// `phase` is missing until the service has reported it.
Status wireGuardStatus(bool enabled, std::optional<networks::TunnelPhase> phase,
                       bool unprotected = false);

// `unprotected` also counts while WireGuard is off, but not while Mullvad holds the ranges.
Status headline(Status mullvad, Status wireGuard, bool unprotected = false);

Names connectionNames(Status mullvad, Status wireGuard);

// What Lockdown mode does while Mullvad is off.
enum class Lockdown {
    Unknown, // the setting isn't known, so nothing is claimed
    Off,
    Blocks,
    Changing, // the setting is saved a moment before the block is there
    Missing,  // it is on, but the system has refused the block
};
// `isSettled`: the state and the setting have been like this for a while.
Lockdown lockdownOf(const tunnel::State &state, std::optional<bool> isOn, bool isSettled);

TrafficNote trafficNote(Status mullvad, Status wireGuard, Lockdown lockdown);

Tone toneOf(Status status);

mascot::State mascotFor(Status mullvad, Status wireGuard);

} // namespace krtek::home
