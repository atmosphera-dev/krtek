// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/connection-status.h"
#include "home/mullvad-access.h"

namespace krtek::home {

// What both columns have to know about the two connections.
struct HomeState {
    // False until the service has told everything. Then nothing else in here counts.
    bool known = false;
    Status mullvad = Status::Disconnected;
    Status wireGuard = Status::Disconnected;
    Access access = Access::LoggedOut;
    // Traffic to WireGuard and local ranges can go out directly, although it should not.
    bool unprotected = false;
    // Nothing of what Mullvad should block is blocked, in any of its states.
    std::optional<networks::MullvadTableProblem> tableProblem{};
    TrafficNote note = TrafficNote::Nothing;

    bool operator==(const HomeState &) const = default;
};

// What to say about Mullvad: never that it blocks while it doesn't.
Status shownMullvadStatus(const HomeState &state);
Status headline(const HomeState &state);
// The names below that headline.
Names connectionNames(const HomeState &state);
mascot::State mascotFor(const HomeState &state);

} // namespace krtek::home
