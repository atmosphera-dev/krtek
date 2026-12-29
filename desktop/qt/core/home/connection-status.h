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
    Unknown, // the setting isn't known, or the block isn't there yet: nothing is claimed
    Off,
    Blocks,
};
Lockdown lockdownOf(const tunnel::State &state, std::optional<bool> isOn);

TrafficNote trafficNote(Status mullvad, Status wireGuard, Lockdown lockdown);

Tone toneOf(Status status);

mascot::State mascotFor(Status mullvad, Status wireGuard);

} // namespace krtek::home
