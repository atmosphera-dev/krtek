// SPDX-License-Identifier: GPL-3.0-or-later
#include "too-many-devices-controller.h"

namespace krtek::app {

TooManyDevicesController::TooManyDevicesController(Session &session)
    : m_session(session), m_devices(session) {
    connect(&session.account, &Account::devicesChanged, this, &TooManyDevicesController::update);
    update();
}

// The list is empty once the login is given up. The page keeps what it says until it is gone.
void TooManyDevicesController::update() {
    const auto count = m_session.account.devices().size();
    if (count > 0)
        m_hasRoom = count < account::mostDevices;
    emit changed();
}

void TooManyDevicesController::logIn() {
    m_session.account.logIn(m_session.account.number());
}

void TooManyDevicesController::cancel() {
    m_session.account.cancelLogin();
}

} // namespace krtek::app
