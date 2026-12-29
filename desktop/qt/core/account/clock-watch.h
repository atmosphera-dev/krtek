// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-time.h"

#include <QElapsedTimer>
#include <QTimer>

#include <functional>

namespace krtek::account {

// Tells when the clock of the computer jumps, within a second.
class ClockWatch : public QObject {
    Q_OBJECT

public:
    using Clock = std::function<QDateTime()>;

    explicit ClockWatch(Clock clock, QObject *parent = nullptr);

signals:
    void jumped();

private:
    void look();

    const Clock m_clock;
    QDateTime m_last;
    QElapsedTimer m_sinceLast;
    QTimer m_timer{this};
};

} // namespace krtek::account
