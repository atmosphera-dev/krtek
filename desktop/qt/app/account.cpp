// SPDX-License-Identifier: GPL-3.0-or-later
#include "account.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.account")

using account::LoginMethod;
using account::LoginPhase;
using account::LoginProblem;
using account::TimeState;
using service::CallError;

// The answer, if this is still true when it comes. If not, it never comes.
template <typename Value, typename Condition>
QFuture<Value> whileTrue(QObject *context, const QFuture<Value> &answer, Condition condition) {
    return QFuture(answer)
        .then(context,
              [condition](const Value &value) {
                  return condition() ? QtFuture::makeReadyValueFuture(value) : QFuture<Value>();
              })
        .unwrap();
}

} // namespace

Account::Account(service::DaemonClient &client, service::ServiceState &service, Clock clock,
                 QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_clock(std::move(clock)),
      m_expiryReader([&client](const QString &number) { return client.getExpiry(number); },
                     m_clock),
      m_clockWatch(m_clock) {
    using Service = service::ServiceState;
    m_timer.setSingleShot(true);
    connect(&m_timer, &QTimer::timeout, this, &Account::lookAtTime);
    connect(&m_clockWatch, &account::ClockWatch::jumped, this, &Account::lookAtTime);
    connect(&m_expiryReader, &account::ExpiryReader::changed, this, &Account::onExpiry);
    connect(&service, &Service::deviceChanged, this, &Account::onDeviceChanged);
    connect(&service, &Service::devicesChanged, this, [this](const account::DeviceList &list) {
        if (list.accountNumber == m_number)
            setDevices(list.devices);
    });
    connect(&service, &Service::accountHistoryChanged, this, &Account::changed);
    connect(&service, &Service::isPerformingPostUpgradeChanged, this, &Account::changed);
}

home::Access Account::access() const {
    return home::mullvadAccess(m_service.device().login, m_time.state == TimeState::Over);
}

QString Account::deviceName() const {
    const auto &device = m_service.device().device;
    return device ? device->name : QString();
}

template <typename Value> QFuture<Value> Account::forThisLogin(const QFuture<Value> &answer) {
    return whileTrue(this, answer, [this, era = m_era] { return era == m_era; });
}

template <typename Value>
QFuture<Value> Account::forAccount(const QString &number, const QFuture<Value> &answer) {
    return whileTrue(this, answer,
                     [this, number] { return m_number.isEmpty() || m_number == number; });
}

void Account::onDeviceChanged() {
    const auto &device = m_service.device();
    const auto before = m_login;
    // The service also tells when only the key or the name of the device is new.
    const bool isSameAccount = m_number == device.accountNumber;
    const bool hadNumber = !m_number.isEmpty();
    m_login = account::loginAfterDevice(before, device.login, isSameAccount);
    if (isLoggedIn()) {
        if (before.phase != LoginPhase::LoggedIn || !isSameAccount)
            ++m_era;
        m_isNewDevice = (m_isNewDevice && isSameAccount) || before.phase == LoginPhase::Working;
        setNumber(device.accountNumber);
        // Mullvad will say the same in a moment.
        if (m_login.isNewAccount() && before != m_login)
            m_time = {.expiry = now(), .state = TimeState::Over};
        refresh();
    } else {
        ++m_era;
        m_isNewDevice = false;
        m_time = {};
        // The account of a removed device can still be deleted.
        if (device.login == account::Login::Revoked)
            setDevices({});
        else
            setNumber({});
        m_expiryReader.forget();
    }
    if (isLoggedIn() && hadNumber && !isSameAccount)
        emit replaced();
    emit changed();
}

void Account::refresh() {
    if (isLoggedIn() && m_client.isConnected())
        m_expiryReader.read(m_number);
}

void Account::readTimeAgain() {
    m_expiryReader.forget();
    refresh();
}

void Account::onExpiry(const std::optional<QDateTime> &expiry) {
    // A new account has no time, also as long as that was not read.
    if (!expiry && m_login.isNewAccount())
        return;
    m_time = account::timeAfter(m_time, expiry, now());
    lookAtTime();
}

// Once an hour, and when the time is over.
void Account::lookAtTime() {
    using namespace std::chrono;
    const auto time = account::timeAfter(m_time, m_time.expiry, now());
    // That somebody has paid stays true until the time is read again.
    if (m_time.state != TimeState::Added || time.state == TimeState::Over)
        m_time = time;
    const milliseconds left(m_time.expiry ? now().msecsTo(*m_time.expiry) + 1 : 0);
    constexpr milliseconds anHour = 1h;
    m_timer.start(left > 0ms ? std::min(left, anHour) : anHour);
    emit changed();
}

void Account::setLogin(const account::LoginState &login) {
    if (m_login == login)
        return;
    m_login = login;
    emit changed();
}

// The devices and the time are those of the account with this number.
void Account::setNumber(const QString &number) {
    if (m_number == number)
        return;
    m_number = number;
    m_time = {};
    if (!m_devices.isEmpty())
        setDevices({});
}

void Account::typeNumber(const QString &number) {
    setNumber(number);
    if (m_login.phase == LoginPhase::Failed)
        m_login = {};
    emit changed();
}

void Account::startLogin(LoginMethod method) {
    ++m_era;
    m_login = {.phase = LoginPhase::Working, .method = method};
    emit changed();
}

void Account::logIn(const QString &number) {
    setNumber(number);
    startLogin(LoginMethod::ExistingAccount);
    qCInfo(log) << "Logging in";
    forThisLogin(m_client.login(number))
        .then(this, [this](const Result<Done, account::LoginError> &result) {
            if (!result)
                onLoginFailed(result.error());
        });
}

void Account::onLoginFailed(account::LoginError error) {
    switch (error) {
    case account::LoginError::InvalidAccount:
        return failLogin(LoginProblem::InvalidAccount);
    case account::LoginError::Communication:
        return failLogin(LoginProblem::Communication);
    case account::LoginError::TooManyDevices:
        // The page about it needs to know which.
        readDevices().then(this, [this](bool isRead) {
            if (isRead)
                setLogin({.phase = LoginPhase::TooManyDevices});
            else
                failLogin(LoginProblem::DeviceList);
        });
    }
}

void Account::failLogin(LoginProblem problem) {
    qCWarning(log) << "The login failed";
    setLogin({.phase = LoginPhase::Failed, .method = m_login.method, .problem = problem});
}

void Account::createAccount() {
    startLogin(LoginMethod::NewAccount);
    qCInfo(log) << "Creating an account";
    forThisLogin(m_client.createAccount())
        .then(this, [this](const Result<QString, CallError> &result) {
            if (!result)
                failLogin(LoginProblem::CreatingAccount);
        });
}

void Account::cancelLogin() {
    ++m_era;
    m_login = {};
    setNumber({});
    emit changed();
}

void Account::forgetSavedNumber() {
    m_client.clearAccountHistory().then(this, [this](const Result<Done, CallError> &result) {
        if (result)
            return m_service.readAccountHistory();
        qCWarning(log) << "The saved account could not be forgotten";
        if (m_login.phase == LoginPhase::LoggedOut)
            setLogin({.phase = LoginPhase::Failed, .problem = LoginProblem::ForgettingAccount});
    });
}

QFuture<bool> Account::logOut(account::LogoutSource source) {
    return m_client.logout(source).then(this, [](const Result<Done, CallError> &result) {
        if (!result)
            qCWarning(log).noquote() << "Logging out failed:" << result.error().message;
        return result.isOk();
    });
}

void Account::finishSetup() {
    if (!m_login.isNewAccount())
        return;
    m_login.method = LoginMethod::ExistingAccount;
    m_isNewDevice = true;
    emit changed();
}

void Account::setDevices(const QList<account::Device> &devices) {
    m_devices = devices;
    emit devicesChanged();
}

QFuture<bool> Account::readDevices() {
    return forThisLogin(m_client.listDevices(m_number))
        .then(this, [this](const Result<QList<account::Device>, CallError> &result) {
            if (result)
                setDevices(result.value());
            else
                qCWarning(log) << "The devices could not be read";
            return result.isOk();
        });
}

// After a failure the device can be gone nevertheless.
QFuture<bool> Account::removeDevice(const QString &id) {
    return forAccount(m_number, m_client.removeDevice(m_number, id))
        .then(this,
              [this, id, number = m_number](const Result<Done, CallError> &result) {
                  if (result)
                      return QtFuture::makeReadyValueFuture(true);
                  qCWarning(log) << "A device could not be removed";
                  return isGone(id, number);
              })
        .unwrap();
}

// Shows what it finds, if that account is still logged in.
QFuture<bool> Account::isGone(const QString &deviceId, const QString &number) {
    return forAccount(number, m_client.listDevices(number))
        .then(this, [this, deviceId,
                     number](const Result<QList<account::Device>, CallError> &result) {
            if (!result) {
                qCWarning(log) << "The devices could not be read";
                return false;
            }
            const auto &devices = result.value();
            if (number == m_number)
                setDevices(devices);
            return std::ranges::find(devices, deviceId, &account::Device::id) == devices.end();
        });
}

QFuture<Result<Done, account::DeletionError>>
Account::deleteAccount(const QString &confirmedNumber) {
    const auto answer = m_client.deleteAccount(confirmedNumber)
                            .then(this, [this](const Result<Done, account::DeletionError> &result) {
                                // The service forgets the number after it has logged out.
                                if (result)
                                    m_service.readAccountHistory();
                                else
                                    qCWarning(log)
                                        << "The account was not deleted:" << result.error();
                                return result;
                            });
    return forAccount(confirmedNumber, answer);
}

QFuture<Result<account::Voucher, account::VoucherError>> Account::redeem(const QString &code) {
    return forThisLogin(m_client.submitVoucher(code));
}

void Account::takeVoucher(const account::Voucher &voucher) {
    if (isLoggedIn())
        m_expiryReader.take(voucher.newExpiry);
}

void Account::setNewDevice(bool isNew) {
    if (m_isNewDevice == isNew)
        return;
    m_isNewDevice = isNew;
    emit changed();
}

} // namespace krtek::app
