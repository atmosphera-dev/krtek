// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account.h"
#include "home/home-texts.h"
#include "home/latest-request.h"
#include "home/notice.h"
#include "home/tunnel-prediction.h"

namespace krtek::app {

// Mullvad's tunnel: what it does, and everything that switches it.
class Connection : public QObject {
    Q_OBJECT

public:
    Connection(service::DaemonClient &client, const service::ServiceState &service,
               Account &account, std::chrono::milliseconds problemStays = std::chrono::seconds(10),
               QObject *parent = nullptr);

    const tunnel::State &state() const { return m_prediction.state(); }
    // Where the internet sees this computer.
    const std::optional<tunnel::Location> &place() const { return m_place; }

    // These do nothing when it makes no sense in this state. If the service is away, they are repeated for a
    // while, but only the newest one.
    QFuture<bool> connectTunnel();
    QFuture<bool> reconnectTunnel();
    QFuture<bool> disconnectTunnel(tunnel::DisconnectSource source);
    // Before the app ends: only one attempt, and nothing is sent after it.
    QFuture<bool> disconnectForGood(tunnel::DisconnectSource source);

    // The same for the buttons in the window, which has a place for a problem.
    void run(home::MullvadAction action);
    // What the last one of those could not do. It goes away again by itself.
    const std::optional<home::MullvadAction> &problem() const { return m_problem; }

    QFuture<bool> setLockdownMode(bool on);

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
    QFuture<bool> report(const char *what, Answer answer);
    using Goal = home::LatestRequest::Goal;
    QFuture<bool> request(Goal goal, quint64 expectation,
                          const home::LatestRequest::Attempt &attempt,
                          const std::function<bool()> &isAllowed);
    // For a click that changes nothing. It may only seem so, because the same is still being sent.
    QFuture<bool> alreadyWanted(Goal goal);
    void setProblem(const std::optional<home::MullvadAction> &problem);
    bool hasService() const;
    void onStateChanged();

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    Account &m_account;
    home::TunnelPrediction m_prediction;
    home::LatestRequest m_requests;
    std::optional<home::MullvadAction> m_problem;
    quint64 m_lastRun = 0;
    QTimer m_problemTimer;
    std::optional<tunnel::Location> m_place;
    bool m_isUnblocking = false;
};

} // namespace krtek::app
