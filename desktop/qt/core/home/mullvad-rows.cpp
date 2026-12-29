// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/mullvad-rows.h"

namespace krtek::home {

MullvadSwitch mullvadSwitch(Status status, Access access) {
    switch (status) {
    case Status::Connected:
    case Status::Connecting:
    case Status::Blocked:
    case Status::Blocking:
    case Status::Disconnecting:
    case Status::Error:
        return {.on = true, .action = SwitchAction::Disconnect};
    case Status::Disconnected:
        return {.on = false,
                .action = access == Access::Ready ? SwitchAction::Connect : SwitchAction::Nothing};
    default:
        return {};
    }
}

AccountProblem accountProblem(Status status, Access access) {
    if (status != Status::Disconnected)
        return AccountProblem::Nothing;
    switch (access) {
    case Access::OutOfTime:
        return AccountProblem::OutOfTime;
    case Access::DeviceRemoved:
        return AccountProblem::DeviceRemoved;
    default:
        return AccountProblem::Nothing;
    }
}

bool showsLogIn(Access access) {
    return access == Access::LoggedOut;
}

bool canOpenLocationRow(Access access) {
    return access == Access::Ready || access == Access::LoggedOut;
}

bool hasLiveConnection(Status status) {
    return status == Status::Connected || status == Status::Connecting;
}

} // namespace krtek::home
