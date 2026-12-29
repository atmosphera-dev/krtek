// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account-state.h"
#include "catalog.h"

#include <optional>

namespace krtek::account {

enum class DeletionProblem {
    NumberDiffers,
    // The app itself doesn't know it, so nothing can be compared.
    NumberUnknown,
    Unreachable,
    // Mullvad did not answer, so nobody knows whether the account is gone.
    MayBeDeleted,
    Failed,
};

// The check before anything is sent. Only the digits count, so it can be pasted the way it is shown.
std::optional<DeletionProblem> numberProblem(const QString &typed, const QString &accountNumber);
DeletionProblem deletionProblem(DeletionError error);
QString deletionProblemText(DeletionProblem problem, const Catalog &catalog);

// What gets lost with the account. Empty when there is no time left on it.
QString lostTimeText(const std::optional<QDateTime> &expiry, const QDateTime &now,
                     const Catalog &catalog);

} // namespace krtek::account
