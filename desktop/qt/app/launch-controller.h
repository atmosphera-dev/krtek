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
    Q_PROPERTY(bool isServiceFailing READ isServiceFailing NOTIFY changed)
    Q_PROPERTY(bool isServiceSilent READ isServiceSilent NOTIFY changed)
    Q_PROPERTY(QString startCommand READ startCommand CONSTANT)
    Q_PROPERTY(QString restartCommand READ restartCommand CONSTANT)
    Q_PROPERTY(QString logCommand READ logCommand CONSTANT)
    Q_PROPERTY(QString resetCommands READ resetCommands CONSTANT)

public:
    explicit LaunchController(Session &session);

    bool isServiceOff() const {
        return m_session.serviceSwitch.unit() == desktop::ServiceUnit::Off;
    }
    bool isServiceFailing() const {
        return m_session.serviceSwitch.unit() == desktop::ServiceUnit::Failing;
    }
    // It runs, but doesn't answer.
    bool isServiceSilent() const {
        return m_session.client.isSilent() &&
               m_session.serviceSwitch.unit() == desktop::ServiceUnit::Fine;
    }
    QString startCommand() const {
        return QStringLiteral("sudo systemctl enable --now krtek-daemon.service");
    }
    QString restartCommand() const { return QStringLiteral("sudo systemctl restart krtek-daemon"); }
    // As the krtek command says them.
    QString logCommand() const { return QStringLiteral("journalctl --unit krtek-daemon"); }
    QString resetCommands() const {
        return QStringLiteral("sudo systemctl disable --now krtek-daemon\n"
                              "sudo /opt/Krtek/resources/krtek-setup reset-firewall");
    }
    Q_INVOKABLE void sendProblemReport();

signals:
    void changed();

private:
    Session &m_session;
};

} // namespace krtek::app
