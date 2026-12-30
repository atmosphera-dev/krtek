// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/tunnel-prediction.h"

#include <utility>

namespace krtek::home {

using tunnel::Phase;

bool canConnect(bool hasService, bool loggedIn, Phase phase) {
    return hasService && loggedIn &&
           (phase == Phase::Disconnected || phase == Phase::Disconnecting || phase == Phase::Error);
}

bool canReconnect(bool hasService, bool loggedIn, Phase phase) {
    return loggedIn && canDisconnect(hasService, phase);
}

bool canDisconnect(bool hasService, Phase phase) {
    return hasService &&
           (phase == Phase::Connected || phase == Phase::Connecting || phase == Phase::Error);
}

TunnelPrediction::TunnelPrediction(QObject *parent, std::chrono::milliseconds patience)
    : QObject(parent) {
    m_patience.setSingleShot(true);
    m_patience.setInterval(patience);
    connect(&m_patience, &QTimer::timeout, this, [this] {
        if (const auto before = std::exchange(m_before, std::nullopt))
            show(*before);
    });
}

quint64 TunnelPrediction::expectConnecting() {
    return expect({.phase = Phase::Connecting});
}

quint64 TunnelPrediction::expectDisconnecting() {
    return expect({.phase = Phase::Disconnecting,
                   .location = m_ownLocation,
                   .afterDisconnect = tunnel::AfterDisconnect::Nothing});
}

void TunnelPrediction::settle(quint64 expectation, bool hasWorked) {
    if (!m_before || expectation != m_expectation)
        return;
    if (hasWorked)
        return m_patience.start();
    const auto before = *m_before;
    forget();
    show(before);
}

void TunnelPrediction::take(tunnel::State state) {
    if (state.phase == Phase::Unknown)
        return;
    forget();
    if (state.phase == Phase::Disconnecting &&
        state.afterDisconnect == tunnel::AfterDisconnect::Reconnect)
        return show({.phase = Phase::Connecting});
    if (state.phase == Phase::Disconnected && state.location)
        m_ownLocation = state.location;
    if (state.phase == Phase::Disconnecting ||
        (state.phase == Phase::Disconnected && !state.location))
        state.location = m_ownLocation;
    show(state);
}

void TunnelPrediction::forget() {
    m_patience.stop();
    m_before.reset();
}

quint64 TunnelPrediction::expect(const tunnel::State &state) {
    m_patience.stop();
    // A second click before the service has answered: what is shown is not real.
    if (!m_before)
        m_before = m_state;
    show(state);
    return ++m_expectation;
}

void TunnelPrediction::show(const tunnel::State &state) {
    m_state = state;
    emit changed();
}

} // namespace krtek::home
