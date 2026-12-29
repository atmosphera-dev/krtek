// SPDX-License-Identifier: GPL-3.0-or-later
#include "account/clock-watch.h"

#include <utility>

namespace krtek::account {

ClockWatch::ClockWatch(Clock clock, QObject *parent)
    : QObject(parent), m_clock(std::move(clock)), m_last(m_clock()) {
    m_sinceLast.start();
    connect(&m_timer, &QTimer::timeout, this, &ClockWatch::look);
    m_timer.start(std::chrono::seconds(1));
}

void ClockWatch::look() {
    const auto now = m_clock();
    const std::chrono::milliseconds passed(m_sinceLast.restart());
    if (hasClockJumped(std::exchange(m_last, now), now, passed))
        emit jumped();
}

} // namespace krtek::account
