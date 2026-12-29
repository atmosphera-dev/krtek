// SPDX-License-Identifier: GPL-3.0-or-later
#include "obfuscation-controllers.h"

namespace krtek::app {

using Service = service::ServiceState;

AntiCensorshipController::AntiCensorshipController(Session &session) : m_session(session) {
    connect(&session.service, &Service::settingsChanged, this, &AntiCensorshipController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &AntiCensorshipController::update);
    update();
}

void AntiCensorshipController::update() {
    m_methods.setRows(
        settings::methodRows(m_session.service.settings().obfuscation, m_session.catalog));
}

void AntiCensorshipController::choose(int row) {
    m_session.mullvadSettings.changeObfuscation(
        [mode = m_methods.rows().at(row).mode](settings::Obfuscation newest) {
            newest.mode = mode;
            return newest;
        });
}

void AntiCensorshipController::openPage(int row) {
    if (const auto page = m_methods.rows().at(row).page)
        m_session.navigation.push(*page);
}

PortController::PortController(Session &session, const PageEntry &entry)
    : m_session(session), m_route(entry.route) {
    connect(&session.service, &Service::settingsChanged, this, &PortController::update);
    connect(&session.service, &Service::relayListChanged, this, &PortController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &PortController::update);
    update();
}

void PortController::update() {
    m_state = settings::portPage(m_route, m_session.service.settings().obfuscation,
                                 m_session.service.relayList().portRanges, m_session.catalog);
    emit changed();
}

std::optional<uint> PortController::portOf(const QString &text) const {
    return settings::portOf(m_route, text, m_session.service.relayList().portRanges);
}

void PortController::choose(int port) {
    m_session.mullvadSettings.changeObfuscation(
        [route = m_route, port](const settings::Obfuscation &newest) {
            return settings::withPort(newest, route, uint(port));
        });
}

void PortController::chooseOther(const QString &text) {
    if (const auto port = portOf(text))
        choose(int(*port));
}

} // namespace krtek::app
