// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "settings/access-methods.h"

#include <QElapsedTimer>
#include <QFuture>
#include <QTimer>

#include <functional>

namespace krtek::app {

// Waits for the answer whether Mullvad's API can be reached in some way, and keeps it for the page. Only the
// newest question counts.
class ApiTest : public QObject {
    Q_OBJECT

public:
    struct Times {
        // So that a quick answer doesn't only flicker.
        std::chrono::milliseconds least{0};
        // Then the result goes away. It stays without this.
        std::optional<std::chrono::milliseconds> shown{};
    };
    explicit ApiTest(const Times &times, QObject *parent = nullptr);

    const settings::AccessTest &state() const { return m_state; }
    void waitFor(const QFuture<bool> &isReachable);
    void forget();

signals:
    void changed();

private:
    void setState(const settings::AccessTest &state);

    const Times m_times;
    settings::AccessTest m_state;
    int m_question = 0;
    QTimer m_end;
};

} // namespace krtek::app
