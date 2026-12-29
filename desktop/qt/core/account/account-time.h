// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDateTime>

#include <chrono>
#include <optional>

namespace krtek::account {

// Added: it was over, and then somebody has paid.
enum class TimeState { Normal, Over, Added };

struct AccountTime {
    // Missing until Mullvad has told it.
    std::optional<QDateTime> expiry{};
    TimeState state = TimeState::Normal;
    // While the expiry is read again: the one before, if the time was over.
    std::optional<QDateTime> ended{};

    bool operator==(const AccountTime &) const = default;
};

// After the expiry was read again, or the time has changed. When the clock was wrong and goes back, the
// expiry is the same as before, so nobody has paid.
AccountTime timeAfter(const AccountTime &before, const std::optional<QDateTime> &expiry,
                      const QDateTime &now);

// Somebody has changed the clock, or the computer was asleep: it has not moved as far as time has passed.
bool hasClockJumped(const QDateTime &before, const QDateTime &now,
                    std::chrono::milliseconds passed);

} // namespace krtek::account
