// SPDX-License-Identifier: GPL-3.0-or-later
#include "home.h"

namespace krtek::app {

Home::Home(const service::ServiceState &service, const Account &account,
           const Connection &connection, const WireGuard &wireGuard, QObject *parent)
    : QObject(parent), m_service(service), m_account(account), m_connection(connection),
      m_wireGuard(wireGuard) {
    connect(&service, &service::ServiceState::contactChanged, this, &Home::changed);
    connect(&account, &Account::changed, this, &Home::changed);
    connect(&connection, &Connection::changed, this, &Home::changed);
    connect(&wireGuard, &WireGuard::changed, this, &Home::changed);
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
    if (const auto &local = m_service.networks().local)
        state.tableProblem = local->mullvadTable;
    state.note = home::trafficNote(
        state.mullvad, state.wireGuard,
        home::lockdownOf(m_connection.state(), m_service.settings().lockdownMode));
    return state;
}

} // namespace krtek::app
