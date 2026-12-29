// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-texts.h"

namespace krtek::account {

// What the page about the account shows.
struct AccountPage {
    Q_GADGET
    Q_PROPERTY(QString deviceName MEMBER deviceName)
    Q_PROPERTY(QString number MEMBER number)
    Q_PROPERTY(QString hiddenNumber MEMBER hiddenNumber)
    Q_PROPERTY(QString paidUntil MEMBER paidUntil)
    Q_PROPERTY(bool isOver MEMBER isOver)

public:
    QString deviceName{};
    QString number{};
    QString hiddenNumber{};
    QString paidUntil{};
    bool isOver = false;

    bool operator==(const AccountPage &) const = default;
};

struct AccountPageInput {
    QString deviceName{};
    QString accountNumber{};
    std::optional<QDateTime> expiry{};
    QDateTime now{};
};

AccountPage accountPage(const AccountPageInput &input, const Catalog &catalog);

} // namespace krtek::account
