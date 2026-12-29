// SPDX-License-Identifier: GPL-3.0-or-later
#include "wireguard.h"

#include "private-networks/tunnel-switch.h"

namespace krtek::app {

WireGuard::WireGuard(const service::ServiceState &service, PolicySaver &saver,
                     std::chrono::milliseconds problemStays, QObject *parent)
    : QObject(parent), m_service(service), m_saver(saver) {
    m_problemTimer.setSingleShot(true);
    m_problemTimer.setInterval(problemStays);
    connect(&m_problemTimer, &QTimer::timeout, this, [this] { setProblem({}); });
    connect(&service, &service::ServiceState::settingsChanged, this, &WireGuard::changed);
    connect(&service, &service::ServiceState::networksChanged, this, &WireGuard::changed);
    connect(&saver, &PolicySaver::isSavingChanged, this, &WireGuard::changed);
}

std::optional<networks::Tunnel> WireGuard::tunnel() const {
    const auto &policy = m_service.settings().privateNetworks;
    return policy ? networks::tunnelOf(*policy) : std::nullopt;
}

const std::optional<networks::TunnelStatus> &WireGuard::status() const {
    return m_service.networks().tunnel;
}

bool WireGuard::isUnprotected() const {
    const auto &local = m_service.networks().local;
    return local && local->unprotected;
}

bool WireGuard::canSwitch() const {
    const auto current = tunnel();
    return current && !m_saver.isSaving() && networks::canSwitchTunnel(*current, status());
}

void WireGuard::switchTo(bool on) {
    if (!canSwitch())
        return;
    setProblem({});
    m_saver.save(
        *m_service.settings().privateNetworks,
        [shown = *tunnel(), on](const networks::Policy &policy) {
            return networks::prepareTunnelSwitch(policy, shown, on);
        },
        [this](const networks::PolicyChange &change) { onFinished(change); });
}

void WireGuard::onFinished(const networks::PolicyChange &change) {
    using Step = networks::PolicyChange::Step;
    if (change.next() == Step::Success)
        setProblem({});
    else
        setProblem(change.next() == Step::Error ? change.error() : networks::PolicyError::Failed);
}

void WireGuard::setProblem(const std::optional<networks::PolicyError> &problem) {
    if (problem)
        m_problemTimer.start();
    if (m_problem == problem)
        return;
    m_problem = problem;
    emit changed();
}

} // namespace krtek::app
