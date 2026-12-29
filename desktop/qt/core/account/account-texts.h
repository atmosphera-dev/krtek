// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "catalog.h"

#include <optional>

namespace krtek::account {

// "1234 5678 9012 3456".
QString numberText(const QString &accountNumber);
// Shows only the last digits, to recognize an account by.
QString maskedNumber(const QString &accountNumber);
// It doesn't tell how long the number is.
inline const QString hiddenNumber = QStringLiteral("•••• •••• •••• ••••");

// 10 to 16 digits.
bool looksLikeAccountNumber(const QString &text);
inline constexpr int shortestAccountNumber = 10;

struct PaidUntil {
    QString text{};
    bool isOver = false;

    bool operator==(const PaidUntil &) const = default;
};
PaidUntil paidUntil(const std::optional<QDateTime> &expiry, const QDateTime &now,
                    const Catalog &catalog);

// "30 days was added, account paid until ...", or without how much was added.
QString timeAddedText(const std::optional<QDateTime> &expiry, std::optional<qint64> secondsAdded,
                      const Catalog &catalog);

} // namespace krtek::account
