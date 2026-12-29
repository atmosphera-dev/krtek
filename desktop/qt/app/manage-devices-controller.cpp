// SPDX-License-Identifier: GPL-3.0-or-later
#include "manage-devices-controller.h"

namespace krtek::app {

ManageDevicesController::ManageDevicesController(Session &session)
    : m_session(session), m_devices(session) {
    connect(&session.account, &Account::devicesChanged, this, &ManageDevicesController::changed);
    connect(&session.account, &Account::changed, this, &ManageDevicesController::onAccountChanged);
    read();
}

// Somebody can log in with another account without logging out first, for example with `krtek`.
void ManageDevicesController::onAccountChanged() {
    if (m_session.account.isLoggedIn() && m_session.account.number() != m_number)
        read();
}

bool ManageDevicesController::isLoading() const {
    return m_isReading && m_devices.isEmpty();
}

bool ManageDevicesController::hasFailed() const {
    return m_wasRead && m_devices.isEmpty();
}

void ManageDevicesController::read() {
    m_wasRead = m_wasRead && m_number == m_session.account.number();
    m_number = m_session.account.number();
    m_isReading = true;
    emit changed();
    m_session.account.readDevices().then(this, [this](bool) {
        m_isReading = false;
        m_wasRead = true;
        emit changed();
    });
}

} // namespace krtek::app
