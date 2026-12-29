// SPDX-License-Identifier: GPL-3.0-or-later
#include "too-many-devices-controller.h"

namespace krtek::app {

TooManyDevicesController::TooManyDevicesController(Session &session)
    : m_session(session), m_devices(session) {
    connect(&session.account, &Account::devicesChanged, this, &TooManyDevicesController::update);
    update();
}

// Once the login goes on or is given up, the page keeps what it says until it is gone.
void TooManyDevicesController::update() {
    if (m_session.account.login().phase == account::LoginPhase::TooManyDevices)
        m_hasRoom = m_session.account.devices().size() < account::mostDevices;
    emit changed();
}

void TooManyDevicesController::logIn() {
    m_session.account.logIn(m_session.account.number());
}

void TooManyDevicesController::cancel() {
    m_session.account.cancelLogin();
}

} // namespace krtek::app
