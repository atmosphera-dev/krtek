// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-time.h"
#include "account/clock-watch.h"
#include "account/expiry-reader.h"
#include "account/login-state.h"
#include "home/mullvad-access.h"
#include "service-state.h"

#include <QTimer>

#include <functional>

namespace krtek::app {

// The Mullvad account: logging in and out, its devices, and the time that it has left. Account numbers
// never get into the log.
class Account : public QObject {
    Q_OBJECT

public:
    using Clock = std::function<QDateTime()>;

    Account(service::DaemonClient &client, service::ServiceState &service,
            Clock clock = &QDateTime::currentDateTimeUtc, QObject *parent = nullptr);

    const account::LoginState &login() const { return m_login; }
    bool isLoggedIn() const { return m_login.phase == account::LoginPhase::LoggedIn; }
    home::Access access() const;
    QString deviceName() const;
    // Of the account that is logged in, and before that what the user has typed so far.
    const QString &number() const { return m_number; }
    // The one that was used last on this computer, or empty.
    const QString &savedNumber() const { return m_service.accountHistory(); }

    // Missing until Mullvad has told it.
    const std::optional<QDateTime> &expiry() const { return m_time.expiry; }
    account::TimeState timeState() const { return m_time.state; }
    QDateTime now() const { return m_clock(); }
    // Reads the time again if it is not fresh, for example because somebody may have paid.
    void refresh();
    // What is known about the time must be wrong.
    void readTimeAgain();

    // Takes an error away too.
    void typeNumber(const QString &number);
    void logIn(const QString &number);
    void createAccount();
    void cancelLogin();
    void forgetSavedNumber();
    // False if that failed.
    QFuture<bool> logOut(account::LogoutSource source);
    // The user has seen the number of the new account, and there is time on it.
    void finishSetup();

    // The devices of the account with `number()`. Missing until they have been read.
    const QList<account::Device> &devices() const { return m_devices; }
    QFuture<bool> readDevices();
    // False if it is still there.
    QFuture<bool> removeDevice(const QString &id);

    QFuture<Result<Done, account::DeletionError>> deleteAccount(const QString &confirmedNumber);
    // The time that it adds counts from `takeVoucher` on, when the user has read about it.
    QFuture<Result<account::Voucher, account::VoucherError>> redeem(const QString &code);
    void takeVoucher(const account::Voucher &voucher);

    // Its name, from a login in this app until the user has closed the notice about it.
    QString newDevice() const { return m_isNewDevice ? deviceName() : QString(); }
    void setNewDevice(bool isNew);

signals:
    // Somebody has logged in with another account, for example with `krtek`, and nobody has logged out
    // before. Comes before `changed`.
    void replaced();
    void changed();
    void devicesChanged();

private:
    // What the pages ask about an account goes through one of these two, so an answer that is too late never
    // comes. Logging out is about whoever is logged in, and the reader of the time knows its account.
    //
    // For what is only of use while this login lasts: not once somebody else has logged in, and also not once
    // nobody is logged in any more.
    template <typename Value> QFuture<Value> forThisLogin(const QFuture<Value> &answer);
    // For what changes the account itself, and so can also end its login: not once another account is here.
    template <typename Value>
    QFuture<Value> forAccount(const QString &number, const QFuture<Value> &answer);
    void onDeviceChanged();
    void onExpiry(const std::optional<QDateTime> &expiry);
    void lookAtTime();
    void setLogin(const account::LoginState &login);
    void setNumber(const QString &number);
    void setDevices(const QList<account::Device> &devices);
    QFuture<bool> isGone(const QString &deviceId, const QString &number);
    void startLogin(account::LoginMethod method);
    void onLoginFailed(account::LoginError error);
    void failLogin(account::LoginProblem problem);

    service::DaemonClient &m_client;
    service::ServiceState &m_service;
    const Clock m_clock;
    account::LoginState m_login;
    // Goes up when a login starts, ends or changes the account. See forThisLogin().
    int m_era = 0;
    QString m_number;
    QList<account::Device> m_devices;
    account::AccountTime m_time;
    bool m_isNewDevice = false;
    account::ExpiryReader m_expiryReader;
    account::ClockWatch m_clockWatch;
    // The texts about the time that is left change by themselves.
    QTimer m_timer{this};
};

} // namespace krtek::app
