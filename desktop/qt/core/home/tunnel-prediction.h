// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "tunnel-state.h"

#include <QTimer>

#include <chrono>

namespace krtek::home {

// Whether a click can do something. Disconnecting needs no login: the command line can block the
// internet without one.
bool canConnect(bool hasService, bool loggedIn, tunnel::Phase phase);
bool canReconnect(bool hasService, bool loggedIn, tunnel::Phase phase);
bool canDisconnect(bool hasService, tunnel::Phase phase);

// The state of Mullvad's tunnel as the app shows it.
//
// After a click it shows at once what comes next, for as long as the request takes. Any state of the service
// takes its place. Without one it goes back to the last real state: at once if the request failed, and a
// little later if it has worked.
class TunnelPrediction : public QObject {
    Q_OBJECT

public:
    explicit TunnelPrediction(QObject *parent = nullptr,
                              std::chrono::milliseconds patience = std::chrono::seconds(3));

    const tunnel::State &state() const { return m_state; }

    // The number is for `settle()`.
    quint64 expectConnecting();
    quint64 expectDisconnecting();
    // The request for this expectation is over. Nothing happens when there is a newer one.
    void settle(quint64 expectation, bool hasWorked);
    // What the service has reported. A state that this version doesn't know changes nothing.
    void take(tunnel::State state);
    // The service is gone, so nothing is expected of it any more.
    void forget();

signals:
    void changed();

private:
    quint64 expect(const tunnel::State &state);
    void show(const tunnel::State &state);

    tunnel::State m_state{.phase = tunnel::Phase::Disconnected};
    // The last real one, while another one is expected.
    std::optional<tunnel::State> m_before;
    quint64 m_expectation = 0;
    QTimer m_patience;
    // Where the computer was seen without Mullvad. The service doesn't tell it all the time.
    std::optional<tunnel::Location> m_ownLocation;
};

} // namespace krtek::home
