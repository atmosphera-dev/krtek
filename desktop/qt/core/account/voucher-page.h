// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "catalog.h"

#include <optional>

namespace krtek::account {

inline constexpr int voucherLength = 16;

// The page to redeem a voucher, besides the code that is typed.
struct VoucherPage {
    Q_GADGET
    Q_PROPERTY(bool isSending MEMBER isSending)
    Q_PROPERTY(bool canSend MEMBER canSend)
    Q_PROPERTY(QString status MEMBER status)
    Q_PROPERTY(QString hint MEMBER hint)

public:
    bool isSending = false;
    bool canSend = false;
    // That it is sent, or what is wrong.
    QString status{};
    QString hint{};

    bool operator==(const VoucherPage &) const = default;
};

struct VoucherInput {
    QString typedCode{};
    QString sentCode{};
    bool isSending = false;
    std::optional<VoucherError> problem{};
};

VoucherPage voucherPage(const VoucherInput &input, const Catalog &catalog);

} // namespace krtek::account
