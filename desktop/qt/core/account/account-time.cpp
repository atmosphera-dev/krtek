// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/account-time.h"

#include "time-left.h"

#include <cstdlib>

namespace krtek::account {

AccountTime timeAfter(const AccountTime &before, const std::optional<QDateTime> &expiry,
                      const QDateTime &now) {
    const auto ended = before.state == TimeState::Over ? before.expiry : before.ended;
    if (!expiry)
        return {.ended = ended};
    if (hasExpired(*expiry, now))
        return {.expiry = expiry, .state = TimeState::Over};
    const bool isPaid = ended && ended != expiry;
    return {.expiry = expiry, .state = isPaid ? TimeState::Added : TimeState::Normal};
}

bool hasClockJumped(const QDateTime &before, const QDateTime &now,
                    std::chrono::milliseconds passed) {
    constexpr qint64 tolerance = 500;
    return std::llabs(before.msecsTo(now) - passed.count()) > tolerance;
}

} // namespace krtek::account
