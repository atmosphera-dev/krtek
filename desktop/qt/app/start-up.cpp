// SPDX-License-Identifier: GPL-3.0-or-later
#include "start-up.h"

#include <QLoggingCategory>

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.start-up")

} // namespace

StartUp::StartUp(service::DaemonClient &client, const service::ServiceState &service,
                 Preferences &preferences, Autostart &autostart, QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_preferences(preferences),
      m_autostart(autostart), m_connects(preferences.values().autoConnect) {
    connect(&preferences, &Preferences::changed, this, &StartUp::onPreferencesChanged);
    connect(&autostart, &Autostart::changed, this, &StartUp::tellService);
    connect(&autostart, &Autostart::changed, this, &StartUp::changed);
}

void StartUp::setConnects(bool on) {
    m_preferences.change([on](auto &values) { values.autoConnect = on; });
}

void StartUp::onPreferencesChanged() {
    const bool connects = m_preferences.values().autoConnect;
    if (std::exchange(m_connects, connects) == connects)
        return;
    tellService();
    emit changed();
}

void StartUp::tellService() {
    const bool connectsByItself = m_connects && launchesApp();
    if (connectsByItself == m_service.settings().autoConnect)
        return;
    m_client.setAutoConnect(connectsByItself)
        .then(this, [](const Result<Done, service::CallError> &result) {
            if (!result)
                qCWarning(log).noquote()
                    << "Changing auto-connect of the service failed:" << result.error().message;
        });
}

} // namespace krtek::app
