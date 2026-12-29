// SPDX-License-Identifier: GPL-3.0-or-later
#include "manage-devices-controller.h"

namespace krtek::app {

ManageDevicesController::ManageDevicesController(Session &session)
    : m_session(session), m_devices(session) {
    connect(&session.account, &Account::devicesChanged, this, &ManageDevicesController::changed);
    read();
}

bool ManageDevicesController::isLoading() const {
    return m_isReading && m_session.account.devices().isEmpty();
}

bool ManageDevicesController::hasFailed() const {
    return m_wasRead && m_session.account.devices().isEmpty();
}

void ManageDevicesController::read() {
    m_isReading = true;
    emit changed();
    m_session.account.readDevices().then(this, [this](bool) {
        m_isReading = false;
        m_wasRead = true;
        emit changed();
    });
}

} // namespace krtek::app
