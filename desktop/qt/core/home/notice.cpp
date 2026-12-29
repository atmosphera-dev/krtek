// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/notice.h"

#include "home/home-texts.h"
#include "private-networks/tunnel-texts.h"

namespace krtek::home {
namespace {

NoticeContent box(const QString &title, const QString &text) {
    return {.shape = NoticeShape::Box, .title = title, .text = text};
}

NoticeContent unprotectedNotice(const Catalog &catalog) {
    auto notice = box(catalog.text(translatable("home-view", "Private ranges are not protected")),
                      networks::unprotectedText(catalog));
    notice.textLines = 5;
    return notice;
}

NoticeContent deviceRemovedNotice(bool unblocks, bool busy, const Catalog &catalog) {
    auto notice =
        box(catalog.text(translatable("device-management", "Device is inactive")),
            catalog.text(translatable(
                "device-management",
                "You have removed this device. To connect again, you will need to log back in.")));
    if (unblocks) {
        notice.text += u' ' + loginUnblocksText(catalog);
        // Both sentences have to fit, because the second one is a warning.
        notice.textLines = 5;
    }
    notice.action = NoticeAction::GoToLogin;
    notice.actionText = catalog.text(translatable("device-management", "Go to login"));
    notice.actionEnabled = !busy;
    return notice;
}

NoticeContent outOfTimeNotice(const Catalog &catalog) {
    auto notice =
        box(catalog.text(translatable("connect-view", "Out of time")),
            catalog.text(
                translatable("connect-view", "You have no more VPN time left on this account.")) +
                u' ' +
                catalog.text(translatable(
                    "connect-view", "Either buy credit on our website or redeem a voucher.")));
    notice.action = NoticeAction::AddTime;
    notice.actionText = catalog.text(translatable("", "Add time"));
    return notice;
}

NoticeContent connectingNotice(const Catalog &catalog) {
    auto notice =
        box(catalog.text(translatable("home-view", "Internet blocked while connecting")),
            catalog.text(translatable("home-view", "Internet traffic waits until Mullvad is up.")));
    notice.inProgress = true;
    return notice;
}

// Why Mullvad blocks. The word above says that it does, so there is no title.
NoticeContent blockedNotice(const std::optional<NoticeContent> &notification) {
    NoticeContent notice = notification.value_or(NoticeContent());
    notice.shape = NoticeShape::Plain;
    notice.title.clear();
    notice.textLines = 6;
    return notice;
}

NoticeContent unblockable(NoticeContent notice, const NoticeInput &input, const Catalog &catalog) {
    if (input.unblock == UnblockAction::Nothing)
        return notice;
    notice.action = NoticeAction::Unblock;
    notice.actionText = catalog.text(translatable("", "Unblock"));
    notice.actionEnabled = !input.busy;
    // The button needs the space.
    notice.titleLines = 1;
    return notice;
}

} // namespace

UnblockAction unblockAction(const tunnel::State &state, Access access) {
    if (access != Access::LoggedOut)
        return UnblockAction::Nothing;
    if (state.phase == tunnel::Phase::Error && !state.error.blockingError)
        return UnblockAction::Disconnect;
    if (state.phase == tunnel::Phase::Disconnected && state.lockedDown)
        return UnblockAction::TurnOffLockdown;
    return UnblockAction::Nothing;
}

bool loginUnblocksInternet(Status mullvad) {
    return mullvad != Status::Disconnected;
}

NoticeKind noticeKind(const HomeState &state, const NoticeReasons &reasons) {
    if (!state.known)
        return NoticeKind::Nothing;
    if (state.tableProblem)
        return NoticeKind::NothingBlocked;
    if (state.mullvad == Status::Error && reasons.notification)
        return NoticeKind::Notification;
    if (state.unprotected)
        return NoticeKind::RangesUnprotected;
    if (reasons.mullvadProblem)
        return NoticeKind::MullvadProblem;
    if (reasons.wireGuardProblem)
        return NoticeKind::WireGuardProblem;
    if (state.access == Access::DeviceRemoved)
        return NoticeKind::DeviceRemoved;
    if (state.access == Access::OutOfTime)
        return NoticeKind::OutOfTime;
    if (state.mullvad == Status::Connecting)
        return NoticeKind::Connecting;
    if (state.mullvad == Status::Blocked)
        return NoticeKind::Blocked;
    if (state.note == TrafficNote::Lockdown)
        return NoticeKind::Traffic;
    if (reasons.notification)
        return NoticeKind::Notification;
    return state.note == TrafficNote::Nothing ? NoticeKind::Nothing : NoticeKind::Traffic;
}

NoticeContent noticeContent(const NoticeInput &input, const Catalog &catalog) {
    const auto &state = input.state;
    switch (noticeKind(state, {.mullvadProblem = !input.mullvadProblem.isEmpty(),
                               .wireGuardProblem = !input.wireGuardProblem.isEmpty(),
                               .notification = input.notification.has_value()})) {
    case NoticeKind::Nothing:
        return {};
    // The word above says "Not protected". There is nothing to press, also not "Unblock".
    case NoticeKind::NothingBlocked:
        return {.shape = NoticeShape::Plain,
                .text = tableProblemText(*state.tableProblem, catalog),
                .textLines = 7};
    case NoticeKind::RangesUnprotected:
        return unblockable(unprotectedNotice(catalog), input, catalog);
    case NoticeKind::MullvadProblem:
        return unblockable(box(mullvadName, input.mullvadProblem), input, catalog);
    case NoticeKind::WireGuardProblem:
        return unblockable(box(wireGuardName, input.wireGuardProblem), input, catalog);
    case NoticeKind::DeviceRemoved:
        return deviceRemovedNotice(loginUnblocksInternet(state.mullvad), input.busy, catalog);
    case NoticeKind::OutOfTime:
        return outOfTimeNotice(catalog);
    case NoticeKind::Connecting:
        return connectingNotice(catalog);
    case NoticeKind::Blocked:
        return unblockable(blockedNotice(input.notification), input, catalog);
    case NoticeKind::Notification:
        return unblockable(*input.notification, input, catalog);
    case NoticeKind::Traffic:
        return unblockable(
            {.shape = NoticeShape::Plain, .text = noteText(state.note, catalog), .textLines = 7},
            input, catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::home
