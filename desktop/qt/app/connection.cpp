// SPDX-License-Identifier: GPL-3.0-or-later
#include "connection.h"

#include "home/connection-details.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.connection")

} // namespace

Connection::Connection(service::DaemonClient &client, const service::ServiceState &service,
                       Account &account, QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_account(account) {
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

QFuture<void> Connection::report(const char *what, Answer answer) {
    return answer.then(this, [what](const Result<Done, service::CallError> &result) {
        if (!result)
            qCWarning(log).noquote() << what << "failed:" << result.error().message;
    });
}

void Connection::connectTunnel() {
    if (!home::canConnect(hasService(), m_account.isLoggedIn(), state().phase))
        return;
    m_prediction.expectConnecting();
    report("Connecting", m_client.connectTunnel());
}

void Connection::reconnectTunnel() {
    if (!home::canReconnect(hasService(), m_account.isLoggedIn(), state().phase))
        return;
    m_prediction.expectConnecting();
    report("Reconnecting", m_client.reconnectTunnel());
}

QFuture<void> Connection::disconnectTunnel(tunnel::DisconnectSource source) {
    if (!home::canDisconnect(hasService(), state().phase))
        return QtFuture::makeReadyVoidFuture();
    m_prediction.expectDisconnecting();
    return report("Disconnecting", m_client.disconnectTunnel(source));
}

QFuture<void> Connection::setLockdownMode(bool on) {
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
    QFuture<void>(answer).then(this, [this] {
        m_isUnblocking = false;
        emit changed();
    });
}

} // namespace krtek::app
