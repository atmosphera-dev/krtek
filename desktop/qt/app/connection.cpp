// SPDX-License-Identifier: GPL-3.0-or-later
#include "connection.h"

#include "home/connection-details.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.connection")

} // namespace

Connection::Connection(service::DaemonClient &client, const service::ServiceState &service,
                       Account &account, std::chrono::milliseconds problemStays, QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_account(account) {
    m_problemTimer.setSingleShot(true);
    m_problemTimer.setInterval(problemStays);
    connect(&m_problemTimer, &QTimer::timeout, this, [this] { setProblem({}); });
    connect(&service, &service::ServiceState::tunnelStateChanged, this,
            [this] { m_prediction.take(m_service.tunnelState()); });
    connect(&service, &service::ServiceState::contactLost, this, [this] { m_prediction.forget(); });
    connect(&m_prediction, &home::TunnelPrediction::changed, this, &Connection::onStateChanged);
}

bool Connection::hasService() const {
    return m_service.contact() == service::ServiceState::Contact::Connected;
}

void Connection::onStateChanged() {
    m_place =
        home::placeAfter(m_place, state(), m_service.settings(), m_service.relayList().countries);
    // Mullvad doesn't let anybody connect whose time is over, so somebody has paid.
    if (state().phase == tunnel::Phase::Connected && m_account.access() == home::Access::OutOfTime)
        m_account.readTimeAgain();
    emit stateChanged();
    emit changed();
}

QFuture<bool> Connection::report(const char *what, Answer answer) {
    return answer.then(this, [what](const Result<Done, service::CallError> &result) {
        if (!result)
            qCWarning(log).noquote() << what << "failed:" << result.error().message;
        return result.isOk();
    });
}

QFuture<bool> Connection::request(Goal goal, quint64 expectation,
                                  const home::LatestRequest::Attempt &attempt,
                                  const std::function<bool()> &isAllowed) {
    return m_requests.send(goal, attempt, isAllowed)
        .then(this, [this, expectation](bool hasWorked) {
            m_prediction.settle(expectation, hasWorked);
            return hasWorked;
        });
}

QFuture<bool> Connection::alreadyWanted(Goal goal) {
    if (const auto sent = m_requests.join(goal))
        return *sent;
    m_requests.replace();
    return QtFuture::makeReadyValueFuture(true);
}

QFuture<bool> Connection::connectTunnel() {
    const auto isLoggedIn = [this] { return m_account.isLoggedIn(); };
    if (!home::canConnect(true, isLoggedIn(), state().phase))
        return alreadyWanted(Goal::Connected);
    return request(
        Goal::Connected, m_prediction.expectConnecting(),
        [this] { return report("Connecting", m_client.connectTunnel()); }, isLoggedIn);
}

QFuture<bool> Connection::reconnectTunnel() {
    const auto isLoggedIn = [this] { return m_account.isLoggedIn(); };
    if (!home::canReconnect(true, isLoggedIn(), state().phase))
        return alreadyWanted(Goal::Connected);
    return request(
        Goal::Connected, m_prediction.expectConnecting(),
        [this] { return report("Reconnecting", m_client.reconnectTunnel()); }, isLoggedIn);
}

QFuture<bool> Connection::disconnectTunnel(tunnel::DisconnectSource source) {
    if (!home::canDisconnect(true, state().phase))
        return alreadyWanted(Goal::Disconnected);
    return request(
        Goal::Disconnected, m_prediction.expectDisconnecting(),
        [this, source] { return report("Disconnecting", m_client.disconnectTunnel(source)); },
        [] { return true; });
}

QFuture<bool> Connection::disconnectForGood(tunnel::DisconnectSource source) {
    // If it is still being sent, the service has not done it yet, whatever the state looks like.
    const bool isOpen = m_requests.isSending(Goal::Disconnected);
    m_requests.replace();
    if (!hasService() || !(isOpen || home::canDisconnect(true, state().phase)))
        return QtFuture::makeReadyValueFuture(true);
    const quint64 expectation = m_prediction.expectDisconnecting();
    return report("Disconnecting", m_client.disconnectTunnel(source))
        .then(this, [this, expectation](bool hasWorked) {
            m_prediction.settle(expectation, hasWorked);
            return hasWorked;
        });
}

void Connection::run(home::MullvadAction action) {
    setProblem({});
    const auto start = [this, action]() -> QFuture<bool> {
        switch (action) {
        case home::MullvadAction::Connect:
            return connectTunnel();
        case home::MullvadAction::Disconnect:
            return disconnectTunnel(tunnel::DisconnectSource::DisconnectButton);
        case home::MullvadAction::Reconnect:
            return reconnectTunnel();
        }
        Q_UNREACHABLE_RETURN({});
    };
    start().then(this, [this, action, number = ++m_lastRun](bool hasWorked) {
        if (!hasWorked && number == m_lastRun)
            setProblem(action);
    });
}

void Connection::setProblem(const std::optional<home::MullvadAction> &problem) {
    if (problem)
        m_problemTimer.start();
    if (m_problem == problem)
        return;
    m_problem = problem;
    emit changed();
}

QFuture<bool> Connection::setLockdownMode(bool on) {
    return report(on ? "Turning on lockdown mode" : "Turning off lockdown mode",
                  m_client.setLockdownMode(on));
}

home::UnblockAction Connection::unblockAction() const {
    return home::unblockAction(state(), m_account.access());
}

void Connection::unblock() {
    const auto action = unblockAction();
    if (m_isUnblocking || action == home::UnblockAction::Nothing)
        return;
    m_isUnblocking = true;
    emit changed();
    const auto answer = action == home::UnblockAction::TurnOffLockdown
                            ? setLockdownMode(false)
                            : disconnectTunnel(tunnel::DisconnectSource::LoginUnblock);
    QFuture<bool>(answer).then(this, [this](bool) {
        m_isUnblocking = false;
        emit changed();
    });
}

} // namespace krtek::app
