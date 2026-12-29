// SPDX-License-Identifier: GPL-3.0-or-later
// The rows of Mullvad on the main page.
#pragma once

#include "home/connection-status.h"
#include "home/mullvad-access.h"

namespace krtek::home {

enum class SwitchAction { Nothing, Connect, Disconnect };

struct MullvadSwitch {
    bool on = false;
    // Nothing when the switch can't be used.
    SwitchAction action = SwitchAction::Nothing;

    bool operator==(const MullvadSwitch &) const = default;
};

// Connecting needs an account, but whatever is on can always be switched off, also on the way and
// after an error.
MullvadSwitch mullvadSwitch(Status status, Access access);

// Why the account doesn't let Mullvad connect. Only a reason while Mullvad is off.
enum class AccountProblem { Nothing, OutOfTime, DeviceRemoved };
AccountProblem accountProblem(Status status, Access access);

// "Log in" only takes the place of the location after the user has logged out. A device that was
// removed from elsewhere keeps the location, because that can happen just before a click.
bool showsLogIn(Access access);
bool canOpenLocationRow(Access access);

// Whether Reconnect, Active features and Connection details have something to act on.
bool hasLiveConnection(Status status);

} // namespace krtek::home
