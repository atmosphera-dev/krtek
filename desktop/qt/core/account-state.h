// SPDX-License-Identifier: GPL-3.0-or-later
// The Mullvad account and its devices.
#pragma once

#include <QDateTime>
#include <QObject>
#include <QString>

#include <optional>

namespace krtek::account {
Q_NAMESPACE

struct Device {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QDateTime created MEMBER created)

public:
    QString id{};
    QString name{};
    QDateTime created{};

    bool operator==(const Device &) const = default;
};

struct DeviceList {
    QString accountNumber{};
    QList<Device> devices{};

    bool operator==(const DeviceList &) const = default;
};

enum class Login { Unknown, LoggedIn, LoggedOut, Revoked };
Q_ENUM_NS(Login)

struct DeviceState {
    Q_GADGET
    Q_PROPERTY(krtek::account::Login login MEMBER login)
    Q_PROPERTY(QString accountNumber MEMBER accountNumber)

public:
    Login login = Login::Unknown;
    // With LoggedIn:
    QString accountNumber{};
    std::optional<Device> device{};

    bool operator==(const DeviceState &) const = default;
};

enum class DeviceEventCause { Unknown, LoggedIn, LoggedOut, Revoked, Updated, RotatedKey };
Q_ENUM_NS(DeviceEventCause)

struct DeviceEvent {
    DeviceEventCause cause = DeviceEventCause::Unknown;
    DeviceState state{};

    bool operator==(const DeviceEvent &) const = default;
};

struct Voucher {
    Q_GADGET
    Q_PROPERTY(QDateTime newExpiry MEMBER newExpiry)
    Q_PROPERTY(qint64 secondsAdded MEMBER secondsAdded)

public:
    QDateTime newExpiry{};
    qint64 secondsAdded = 0;

    bool operator==(const Voucher &) const = default;
};

enum class LoginError { InvalidAccount, TooManyDevices, Communication };
Q_ENUM_NS(LoginError)

enum class AccountDataError { InvalidAccount, Communication };
Q_ENUM_NS(AccountDataError)

enum class VoucherError { Invalid, AlreadyUsed, Failed };
Q_ENUM_NS(VoucherError)

// "MayBeDeleted": Mullvad did not answer, so nobody knows.
enum class DeletionError { NumberDiffers, Unreachable, MayBeDeleted, Failed };
Q_ENUM_NS(DeletionError)

// Who asked to log out. The service writes it to its log.
enum class LogoutSource { LogoutButton, DeviceRevoked };
Q_ENUM_NS(LogoutSource)

// As the service gets it: "desktop gui-logout-button".
QString sourceText(LogoutSource source);

} // namespace krtek::account
