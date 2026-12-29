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
    TrafficNote note = TrafficNote::Nothing;

    bool operator==(const HomeState &) const = default;
};

} // namespace krtek::home
