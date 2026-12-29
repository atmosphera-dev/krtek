// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "connection.h"
#include "wireguard.h"

namespace krtek::app {

// What the two connections do together. Both columns of the window show it.
class Home : public QObject {
    Q_OBJECT

public:
    Home(const service::ServiceState &service, const Account &account, const Connection &connection,
         const WireGuard &wireGuard,
         std::chrono::milliseconds lockdownPatience = std::chrono::milliseconds(500),
         QObject *parent = nullptr);

    home::HomeState state() const;

signals:
    void changed();

private:
    void update();
    home::Lockdown lockdown() const;

    const service::ServiceState &m_service;
    const Account &m_account;
    const Connection &m_connection;
    const WireGuard &m_wireGuard;
    // Runs while Lockdown mode is on without its block.
    QTimer m_lockdownPatience;
    bool m_isLockdownSettled = false;
};

} // namespace krtek::app
