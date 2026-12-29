// SPDX-License-Identifier: GPL-3.0-or-later
#include "account.h"

#include "time-left.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.account")

} // namespace

Account::Account(service::DaemonClient &client, const service::ServiceState &service, Clock clock,
                 QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_clock(std::move(clock)) {
    m_timer.setSingleShot(true);
    connect(&m_timer, &QTimer::timeout, this, [this] {
        waitForNextText();
        emit changed();
    });
    connect(&service, &service::ServiceState::deviceChanged, this, &Account::onDeviceChanged);
}

bool Account::isLoggedIn() const {
    return m_service.device().login == account::Login::LoggedIn;
}

home::Access Account::access() const {
    return home::mullvadAccess(m_service.device().login,
                               m_expiry && hasExpired(*m_expiry, m_clock()));
}

QString Account::deviceName() const {
    const auto &device = m_service.device().device;
    return device ? device->name : QString();
}

void Account::onDeviceChanged() {
    const QString number = m_service.device().accountNumber;
    if (m_accountNumber != number) {
        m_accountNumber = number;
        m_expiry.reset();
    }
    if (!isLoggedIn())
        m_isNewDevice = false;
    refresh();
    emit changed();
}

void Account::refresh() {
    if (!isLoggedIn())
        return;
    m_client.getExpiry(m_accountNumber)
        .then(this, [this, number = m_accountNumber](
                        const Result<QDateTime, account::AccountDataError> &result) {
            if (!result) {
                qCWarning(log) << "The time that is left could not be read";
            } else if (number == m_accountNumber) {
                m_expiry = result.value();
                waitForNextText();
                emit changed();
            }
        });
}

// Once an hour, and when the time is over.
void Account::waitForNextText() {
    using namespace std::chrono;
    const milliseconds left(m_expiry ? m_clock().msecsTo(*m_expiry) + 1 : 0);
    constexpr milliseconds anHour = 1h;
    m_timer.start(left > 0ms ? std::min(left, anHour) : anHour);
}

QFuture<bool> Account::logOutRemovedDevice() {
    return m_client.logout(account::LogoutSource::DeviceRevoked)
        .then(this, [](const Result<Done, service::CallError> &result) {
            if (!result)
                qCWarning(log).noquote() << "Logging out failed:" << result.error().message;
            return result.isOk();
        });
}

void Account::setNewDevice(bool isNew) {
    if (m_isNewDevice == isNew)
        return;
    m_isNewDevice = isNew;
    emit changed();
}

} // namespace krtek::app
