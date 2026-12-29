// SPDX-License-Identifier: GPL-3.0-or-later
#include "home.h"

namespace krtek::app {

Home::Home(const service::ServiceState &service, const Account &account,
           const Connection &connection, const WireGuard &wireGuard,
           std::chrono::milliseconds lockdownPatience, QObject *parent)
    : QObject(parent), m_service(service), m_account(account), m_connection(connection),
      m_wireGuard(wireGuard) {
    m_lockdownPatience.setSingleShot(true);
    m_lockdownPatience.setInterval(lockdownPatience);
    connect(&m_lockdownPatience, &QTimer::timeout, this, [this] {
        m_isLockdownSettled = true;
        emit changed();
    });
    connect(&service, &service::ServiceState::settingsChanged, this, &Home::update);
    connect(&service, &service::ServiceState::contactChanged, this, &Home::update);
    connect(&account, &Account::changed, this, &Home::update);
    connect(&connection, &Connection::changed, this, &Home::update);
    connect(&wireGuard, &WireGuard::changed, this, &Home::update);
}

home::Lockdown Home::lockdown() const {
    return home::lockdownOf(m_connection.state(), m_service.settings().lockdownMode,
                            m_isLockdownSettled);
}

void Home::update() {
    const auto now = lockdown();
    if (now != home::Lockdown::Changing && now != home::Lockdown::Missing) {
        m_lockdownPatience.stop();
        m_isLockdownSettled = false;
    } else if (!m_isLockdownSettled && !m_lockdownPatience.isActive()) {
        m_lockdownPatience.start();
    }
    emit changed();
}

home::HomeState Home::state() const {
    const auto tunnel = m_wireGuard.tunnel();
    const auto &status = m_wireGuard.status();
    home::HomeState state{
        .known = m_service.contact() == service::ServiceState::Contact::Connected,
        .mullvad = home::mullvadStatus(m_connection.state()),
        .wireGuard = home::wireGuardStatus(tunnel && tunnel->enabled,
                                           status ? std::optional(status->phase) : std::nullopt,
                                           m_wireGuard.isUnprotected()),
        .access = m_account.access(),
        .unprotected = m_wireGuard.isUnprotected()};
    state.note = home::trafficNote(state.mullvad, state.wireGuard, lockdown());
    return state;
}

} // namespace krtek::app
