// SPDX-License-Identifier: GPL-3.0-or-later
#include "quit.h"

#include "private-networks/prepared-change.h"
#include "settings/settings-overview.h"

namespace krtek::app {

Quit::Quit(const service::ServiceState &service, Connection &connection, PolicySaver &saver,
           EndApp endApp, QObject *parent)
    : QObject(parent), m_service(service), m_connection(connection), m_saver(saver),
      m_endApp(std::move(endApp)) {
    connect(&service, &service::ServiceState::contactChanged, this, &Quit::changed);
    connect(&service, &service::ServiceState::settingsChanged, this, &Quit::changed);
    connect(&connection, &Connection::changed, this, &Quit::changed);
}

bool Quit::hasService() const {
    return m_service.contact() == service::ServiceState::Contact::Connected;
}

// Without a service, or with settings that the app can't change, WireGuard stays as it is.
bool Quit::isWireGuardOn() const {
    if (!hasService() || !networks::canChangePolicy(m_saver.condition()))
        return false;
    const auto tunnel = networks::tunnelOf(*m_saver.policy());
    return tunnel && tunnel->enabled;
}

bool Quit::disconnects() const {
    return settings::quitDisconnects(home::mullvadStatus(m_connection.state()), isWireGuardOn());
}

bool Quit::isPossible() const {
    return settings::canQuit(m_saver.condition(), hasService(), m_isQuitting);
}

void Quit::start() {
    if (!isPossible())
        return;
    setQuitting(true, {});
    if (isWireGuardOn())
        turnOffWireGuard();
    else
        disconnectAndEnd(tunnel::DisconnectSource::QuitButton);
}

void Quit::startFromTray() {
    disconnectAndEnd(tunnel::DisconnectSource::TrayDisconnectQuit);
}

void Quit::turnOffWireGuard() {
    const auto policy = *m_saver.policy();
    m_saver.save(
        policy,
        [shown = *networks::tunnelOf(policy)](const networks::Policy &newest) {
            return networks::prepareTunnelSwitch(newest, shown, {.enabled = false});
        },
        [this](const networks::PolicyChange &change) {
            if (change.problem())
                setQuitting(false, change.problem());
            else
                disconnectAndEnd(tunnel::DisconnectSource::QuitButton);
        });
}

// Mullvad doesn't keep the app open: the service ends the connection, or it will not at all.
void Quit::disconnectAndEnd(tunnel::DisconnectSource source) {
    m_connection.disconnectForGood(source).then(this, [this](bool) { m_endApp(); });
}

void Quit::setQuitting(bool isQuitting, const networks::MaybeProblem &problem) {
    m_isQuitting = isQuitting;
    m_problem = problem;
    emit changed();
}

} // namespace krtek::app
