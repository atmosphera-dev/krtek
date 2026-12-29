// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/voucher-page.h"

#include "account/account-texts.h"

namespace krtek::account {
namespace {

Message problemText(VoucherError problem) {
    switch (problem) {
    case VoucherError::Invalid:
        return translatable("redeem-voucher-view", "Voucher code is invalid.");
    case VoucherError::AlreadyUsed:
        return translatable("redeem-voucher-view", "Voucher code has already been used.");
    case VoucherError::Failed:
        break;
    }
    return translatable("redeem-voucher-view", "An error occurred.");
}

} // namespace

VoucherPage voucherPage(const VoucherInput &input, const Catalog &catalog) {
    VoucherPage page{.isSending = input.isSending,
                     .canSend = !input.isSending && input.typedCode.size() >= voucherLength};
    if (input.isSending) {
        page.status = catalog.text(translatable("redeem-voucher-view", "Verifying voucher..."));
    } else if (input.problem) {
        page.status = catalog.text(problemText(*input.problem));
        if (*input.problem == VoucherError::Invalid && looksLikeAccountNumber(input.sentCode))
            page.hint = catalog.text(translatable(
                "redeem-voucher-view",
                "It looks like you’ve entered an account number instead of a voucher code. If you "
                "would like to change the active account, please log out first."));
    }
    return page;
}

} // namespace krtek::account
