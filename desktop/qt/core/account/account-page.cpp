// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/account-page.h"

#include "capital-letters.h"

namespace krtek::account {

AccountPage accountPage(const AccountPageInput &input, const Catalog &catalog) {
    const auto paid = paidUntil(input.expiry, input.now, catalog);
    return {.deviceName = deviceNameText(input.deviceName),
            .number = numberText(input.accountNumber),
            .hiddenNumber = hiddenNumber,
            .paidUntil = paid.text,
            .isOver = paid.isOver};
}

} // namespace krtek::account
