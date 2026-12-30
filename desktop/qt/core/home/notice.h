// SPDX-License-Identifier: GPL-3.0-or-later
// The one place for notices, in the left column.
#pragma once

#include "catalog.h"
#include "home/home-state.h"
#include "home/notice-content.h"

namespace krtek::home {

// What lets traffic through again while the app blocks it.
enum class UnblockAction { Nothing, TurnOffLockdown, Disconnect };

// Only without an account, because then Mullvad can't be turned on instead. Nothing when nothing is
// blocked, or when blocking has failed.
UnblockAction unblockAction(const tunnel::State &state, Access access);

// Going to login after the device was removed ends the connection, and with it any blocking.
bool loginUnblocksInternet(Status mullvad);

enum class NoticeKind {
    Nothing,
    NothingBlocked,
    RangesUnprotected,
    MullvadProblem,
    WireGuardProblem,
    DeviceRemoved,
    OutOfTime,
    Connecting,
    Blocked,
    Notification,
    Traffic,
};

// Only the most important one is shown. First that nothing is blocked, then that traffic might be leaking, then the answer to what
// the user just did, which goes away again. After that what stops Mullvad from working, what is
// blocked right now, and everything else.
struct NoticeReasons {
    bool mullvadProblem = false;
    bool wireGuardProblem = false;
    bool notification = false;
};
NoticeKind noticeKind(const HomeState &state, const NoticeReasons &reasons);

struct NoticeInput {
    HomeState state{};
    // Why turning Mullvad on or off did nothing.
    QString mullvadProblem{};
    // Why the last change to WireGuard was not saved.
    QString wireGuardProblem{};
    std::optional<NoticeContent> notification{};
    UnblockAction unblock = UnblockAction::Nothing;
    // The action is on its way, so it can't be started again.
    bool busy = false;
};

// The notice with all its texts. It is Hidden when there is nothing to say.
NoticeContent noticeContent(const NoticeInput &input, const Catalog &catalog);

} // namespace krtek::home
