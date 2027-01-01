// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Auto-connect & Lockdown mode".
class AutoConnectController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    Q_PROPERTY(bool connects READ connects NOTIFY changed)
    // Lockdown mode also matters without Mullvad, so only connecting to it needs an account.
    Q_PROPERTY(bool canConnect READ canConnect NOTIFY changed)
    Q_PROPERTY(bool lockdownMode READ lockdownMode NOTIFY changed)
    // Whether the question about lockdown mode is on the screen.
    Q_PROPERTY(bool asksForLockdown READ asksForLockdown NOTIFY changed)

public:
    explicit AutoConnectController(Session &session);

    bool connects() const { return m_session.startUp.connects(); }
    bool canConnect() const { return m_session.account.isLoggedIn(); }
    bool lockdownMode() const { return m_session.service.settings().lockdownMode; }
    bool asksForLockdown() const { return m_asksForLockdown; }

    Q_INVOKABLE void setConnects(bool on) { m_session.startUp.setConnects(on); }
    // Asks before it is turned on.
    Q_INVOKABLE void setLockdownMode(bool on);
    Q_INVOKABLE void enableLockdown();
    Q_INVOKABLE void keepLockdownOff();

signals:
    void changed();

private:
    void ask(bool asks);

    Session &m_session;
    bool m_asksForLockdown = false;
};

} // namespace krtek::app
