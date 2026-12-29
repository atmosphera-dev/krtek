// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/service-unit.h"

#include <QObject>
#include <QStringList>

namespace krtek::app {

// Whether Krtek's service was never turned on or was stopped, which some packages leave to the user, or
// can't be started.
class ServiceSwitch : public QObject {
    Q_OBJECT

public:
    // `command` prints the properties of the service.
    explicit ServiceSwitch(const QStringList &command = systemctl, QObject *parent = nullptr);

    inline static const QStringList systemctl{
        QStringLiteral("systemctl"), QStringLiteral("show"), QStringLiteral("krtek-daemon.service"),
        QStringLiteral("--property"), QStringLiteral("ActiveState,NRestarts")};

    desktop::ServiceUnit unit() const { return m_unit; }
    // Only the newest check counts.
    void check();

signals:
    void changed();

private:
    const QStringList m_command;
    quint64 m_lastCheck = 0;
    desktop::ServiceUnit m_unit = desktop::ServiceUnit::Fine;
};

} // namespace krtek::app
