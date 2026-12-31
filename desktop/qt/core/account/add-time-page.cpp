// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/add-time-page.h"

#include "account/account-texts.h"
#include "capital-letters.h"

using namespace Qt::StringLiterals;

namespace krtek::account {
namespace {

Message titleOf(const AddTimeInput &input) {
    if (input.login.isNewAccount())
        return translatable("connect-view", "Congrats!");
    return input.time == TimeState::Over ? translatable("connect-view", "Out of time")
                                         : translatable("", "Add time");
}

QString messageOf(const AddTimeInput &input, bool hasDisconnect, const Catalog &catalog) {
    const QString how = catalog.text(
        hasDisconnect
            ? translatable("connect-view", "To add more, you will need to disconnect and access "
                                           "the Internet with an unsecure connection.")
            : translatable("connect-view",
                           "Either buy credit on Mullvad's website or redeem a voucher."));
    if (input.login.isNewAccount())
        return catalog.text(translatable("connect-view", "To start using the app, you first need "
                                                         "to add time to your account.")) +
               u' ' + how;
    if (input.time == TimeState::Over)
        return catalog.text(translatable("connect-view",
                                         "You have no more VPN time left on this account.")) +
               u' ' + how;
    return how;
}

} // namespace

bool isInternetBlocked(const tunnel::State &tunnel) {
    switch (tunnel.phase) {
    case tunnel::Phase::Connecting:
    case tunnel::Phase::Disconnecting:
        return true;
    case tunnel::Phase::Disconnected:
        return tunnel.lockedDown;
    case tunnel::Phase::Error:
        return !tunnel.error.blockingError;
    default:
        return false;
    }
}

AddTimePage addTimePage(const AddTimeInput &input, const Catalog &catalog) {
    const bool isNew = input.login.isNewAccount();
    const bool hasDisconnect = input.isBlocked && !input.lockdownMode;
    AddTimePage page{.title = catalog.text(titleOf(input)),
                     .isNewAccount = isNew,
                     .message = messageOf(input, hasDisconnect, catalog),
                     .buyText = catalog.text(isNew ? translatable("", "Buy credit")
                                                   : translatable("", "Buy more credit")),
                     .canBuy = !hasDisconnect,
                     .isLockedDown = input.isBlocked && input.lockdownMode,
                     .hasDisconnect = hasDisconnect};
    if (isNew) {
        page.accountNumber = numberText(input.accountNumber);
        page.deviceName =
            catalog.text(translatable("device-management", "Device name: %(deviceName)s"),
                         {{u"deviceName"_s, deviceNameText(input.deviceName)}});
    }
    return page;
}

} // namespace krtek::account
