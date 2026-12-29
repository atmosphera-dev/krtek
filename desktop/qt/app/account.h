// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "home/mullvad-access.h"
#include "service-state.h"

#include <QTimer>

#include <functional>

namespace krtek::app {

// The account that is logged in, and the time that it has left.
class Account : public QObject {
    Q_OBJECT

public:
    using Clock = std::function<QDateTime()>;

    Account(service::DaemonClient &client, const service::ServiceState &service,
            Clock clock = &QDateTime::currentDateTimeUtc, QObject *parent = nullptr);

    bool isLoggedIn() const;
    home::Access access() const;
    QString deviceName() const;
    // Missing until Mullvad has told it.
    const std::optional<QDateTime> &expiry() const { return m_expiry; }
    QDateTime now() const { return m_clock(); }

    // Reads the time again, for example because somebody may have paid.
    void refresh();
    // Ends the session of a device that was removed. False if that failed.
    QFuture<bool> logOutRemovedDevice();

    // Its name, from a login in this app until the user has closed the notice about it.
    QString newDevice() const { return m_isNewDevice ? deviceName() : QString(); }
    void setNewDevice(bool isNew);

signals:
    void changed();

private:
    void onDeviceChanged();
    void waitForNextText();

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    const Clock m_clock;
    QString m_accountNumber;
    std::optional<QDateTime> m_expiry;
    bool m_isNewDevice = false;
    // The texts about the time that is left change by themselves.
    QTimer m_timer{this};
};

} // namespace krtek::app
