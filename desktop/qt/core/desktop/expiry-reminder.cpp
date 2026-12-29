// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/expiry-reminder.h"

#include "time-left.h"

#include <chrono>

namespace krtek::desktop {
namespace {

// Also when the clock was set back.
bool isTimeToRemind(const std::optional<QDateTime> &last, const QDateTime &now) {
    using namespace std::chrono;
    if (!last)
        return true;
    const milliseconds passed(last->msecsTo(now));
    return passed < 0ms || passed >= 12h;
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

} // namespace krtek::desktop
