// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "autostart.h"
#include "preferences.h"
#include "service-state.h"

namespace krtek::app {

// What happens when the computer starts. The service connects by itself only if the user wants both: the
// app to start, and the app to connect when it does.
class StartUp : public QObject {
    Q_OBJECT

public:
    StartUp(service::DaemonClient &client, const service::ServiceState &service,
            Preferences &preferences, Autostart &autostart, QObject *parent = nullptr);

    bool launchesApp() const { return m_autostart.isOn(); }
    void setLaunchesApp(bool on) { m_autostart.setOn(on); }
    bool connects() const { return m_connects; }
    void setConnects(bool on);

signals:
    void changed();

private:
    void onPreferencesChanged();
    void tellService();
    void sendWanted();

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    Preferences &m_preferences;
    Autostart &m_autostart;
    bool m_connects;
    // What the service should have, until it has taken it. Kept over a lost connection.
    std::optional<bool> m_wanted;
    bool m_isSending = false;
    // What the service has taken, until its settings with it arrive.
    std::optional<bool> m_taken;
};

} // namespace krtek::app
