// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QStringList>

namespace krtek::app {

// Whether Krtek's service was never turned on, or was stopped. Some packages leave that to the user.
class ServiceSwitch : public QObject {
    Q_OBJECT

public:
    // `command` prints the state of the service.
    explicit ServiceSwitch(const QStringList &command = systemctl, QObject *parent = nullptr);

    inline static const QStringList systemctl{QStringLiteral("systemctl"),
                                              QStringLiteral("is-active"),
                                              QStringLiteral("krtek-daemon.service")};

    bool isTurnedOff() const { return m_isTurnedOff; }
    // Only the newest check counts.
    void check();

signals:
    void changed();

private:
    void take(const QByteArray &answer);

    const QStringList m_command;
    quint64 m_lastCheck = 0;
    bool m_isTurnedOff = false;
};

} // namespace krtek::app
