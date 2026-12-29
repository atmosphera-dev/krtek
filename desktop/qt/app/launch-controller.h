// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// The page while the service can't be reached.
class LaunchController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool isServiceOff READ isServiceOff NOTIFY changed)
    Q_PROPERTY(QString startCommand READ startCommand CONSTANT)

public:
    explicit LaunchController(Session &session);

    bool isServiceOff() const { return m_session.serviceSwitch.isTurnedOff(); }
    QString startCommand() const {
        return QStringLiteral("sudo systemctl enable --now krtek-daemon.service");
    }
    Q_INVOKABLE void sendProblemReport();

signals:
    void changed();

private:
    Session &m_session;
};

} // namespace krtek::app
