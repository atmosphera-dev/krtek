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
// After a click it shows at once what comes next. Any state of the service takes its place, and
// without one it goes back to the last real state.
class TunnelPrediction : public QObject {
    Q_OBJECT

public:
    explicit TunnelPrediction(QObject *parent = nullptr,
                              std::chrono::milliseconds patience = std::chrono::seconds(3));

    const tunnel::State &state() const { return m_state; }

    void expectConnecting();
    void expectDisconnecting();
    // What the service has reported. A state that this version doesn't know changes nothing.
    void take(tunnel::State state);
    // The service is gone, so nothing is expected of it any more.
    void forget();

signals:
    void changed();

private:
    void expect(const tunnel::State &state);
    void show(const tunnel::State &state);

    tunnel::State m_state{.phase = tunnel::Phase::Disconnected};
    // The last real one, while another one is expected.
    std::optional<tunnel::State> m_before;
    QTimer m_patience;
    // Where the computer was seen without Mullvad. The service doesn't tell it all the time.
    std::optional<tunnel::Location> m_ownLocation;
};

} // namespace krtek::home
