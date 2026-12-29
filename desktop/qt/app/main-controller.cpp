// SPDX-License-Identifier: GPL-3.0-or-later
#include "main-controller.h"

namespace krtek::app {

MainController::MainController(Session &session) : m_session(session) {
    using Service = service::ServiceState;
    connect(&session.home, &Home::changed, this, &MainController::update);
    connect(&session.service, &Service::settingsChanged, this, &MainController::update);
    connect(&session.service, &Service::relayListChanged, this, &MainController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &MainController::update);
    update();
}

void MainController::update() {
    m_state = home::mainPage({.state = m_session.home.state(),
                              .tunnel = m_session.connection.state(),
                              .place = m_session.connection.place(),
                              .settings = m_session.service.settings(),
                              .countries = m_session.service.relayList().countries,
                              .wireGuard = m_session.wireGuard.tunnel(),
                              .wireGuardStatus = m_session.wireGuard.status(),
                              .canSwitchWireGuard = m_session.wireGuard.canSwitch()},
                             m_session.catalog);
    emit changed();
}

void MainController::switchMullvad(bool on) {
    if (on)
        m_session.connection.connectTunnel();
    else
        m_session.connection.disconnectTunnel(tunnel::DisconnectSource::DisconnectButton);
}

void MainController::openLocation() {
    m_session.navigation.push(m_state.showsLogIn ? Route::Login : Route::SelectLocation);
}

void MainController::reconnect() {
    m_session.connection.reconnectTunnel();
}

void MainController::openFeatures() {
    m_session.navigation.push(Route::ActiveFeatures);
}

void MainController::openDetails() {
    m_session.navigation.push(Route::ConnectionDetails);
}

void MainController::switchWireGuard(bool on) {
    m_session.wireGuard.switchTo(on);
}

void MainController::openWireGuard() {
    m_session.navigation.push(Route::WireGuardSettings);
}

} // namespace krtek::app
