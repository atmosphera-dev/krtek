// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/expiry-reminder.h"

#include "time-left.h"

#include <algorithm>

using namespace std::chrono_literals;

namespace krtek::desktop {
namespace {

constexpr std::chrono::milliseconds pause = 12h;

// Also when the clock was set back.
bool isTimeToRemind(const std::optional<QDateTime> &last, const QDateTime &now) {
    if (!last)
        return true;
    const std::chrono::milliseconds passed(last->msecsTo(now));
    return passed < 0ms || passed >= pause;
}

} // namespace

ExpiryReminder::News ExpiryReminder::look(const std::optional<QDateTime> &expiry,
                                          const QDateTime &now, bool isDisconnected) {
    if (!expiry)
        return News::Nothing;
    if (isCloseToExpiry(*expiry, now)) {
        if (!isTimeToRemind(m_last, now))
            return News::Nothing;
        m_last = now;
        return News::SoonOver;
    }
    m_last.reset();
    return hasExpired(*expiry, now) && isDisconnected ? News::Over : News::AllGood;
}

std::optional<std::chrono::milliseconds>
ExpiryReminder::nextLook(const std::optional<QDateTime> &expiry, const QDateTime &now) const {
    if (!expiry || hasExpired(*expiry, now))
        return {};
    const auto due = isCloseToExpiry(*expiry, now)
                         ? m_last.value_or(now).addDuration(m_last ? pause : 0ms)
                         : expiry->addDays(-3);
    return std::max(0ms, std::chrono::milliseconds(now.msecsTo(due)));
}

} // namespace krtek::desktop
