// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account.h"
#include "home/notice.h"
#include "home/tunnel-prediction.h"

namespace krtek::app {

// Mullvad's tunnel: what it does, and everything that switches it.
class Connection : public QObject {
    Q_OBJECT

public:
    Connection(service::DaemonClient &client, const service::ServiceState &service,
               Account &account, QObject *parent = nullptr);

    const tunnel::State &state() const { return m_prediction.state(); }
    // Where the internet sees this computer.
    const std::optional<tunnel::Location> &place() const { return m_place; }

    // These do nothing when it makes no sense in this state.
    void connectTunnel();
    void reconnectTunnel();
    QFuture<void> disconnectTunnel(tunnel::DisconnectSource source);

    QFuture<void> setLockdownMode(bool on);

    home::UnblockAction unblockAction() const;
    // Lets traffic through again, for somebody who is logged out.
    void unblock();
    bool isUnblocking() const { return m_isUnblocking; }

signals:
    void changed();
    // The state, also when only a detail of it is new.
    void stateChanged();

private:
    using Answer = service::DaemonClient::Answer<Done>;
    QFuture<void> report(const char *what, Answer answer);
    bool hasService() const;
    void onStateChanged();

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    Account &m_account;
    home::TunnelPrediction m_prediction;
    std::optional<tunnel::Location> m_place;
    bool m_isUnblocking = false;
};

} // namespace krtek::app
