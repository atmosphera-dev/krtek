// SPDX-License-Identifier: GPL-3.0-or-later
#include "auto-connect-controller.h"

namespace krtek::app {

AutoConnectController::AutoConnectController(Session &session) : m_session(session) {
    connect(&session.startUp, &StartUp::changed, this, &AutoConnectController::changed);
    connect(&session.account, &Account::changed, this, &AutoConnectController::changed);
    connect(&session.service, &service::ServiceState::settingsChanged, this,
            &AutoConnectController::changed);
}

void AutoConnectController::setLockdownMode(bool on) {
    if (on)
        ask(true);
    else
        m_session.connection.setLockdownMode(false);
}

void AutoConnectController::enableLockdown() {
    ask(false);
    m_session.connection.setLockdownMode(true);
}

void AutoConnectController::keepLockdownOff() {
    ask(false);
}

void AutoConnectController::ask(bool asks) {
    m_asksForLockdown = asks;
    emit changed();
}

} // namespace krtek::app
