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
    connect(&service, &service::ServiceState::settingsChanged, this, [this] {
        m_stored = m_service.settings().autoConnect;
        m_hasNews = true;
    });
    connect(&service, &service::ServiceState::connected, this, &StartUp::sendWanted);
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
    m_wanted = m_connects && launchesApp();
    sendWanted();
}

// One at a time, so that the last choice is the one that stays. What the service could not take is sent again
// after the next connect. Changes that others make in the service are left alone.
void StartUp::sendWanted() {
    if (!m_wanted || m_isSending ||
        m_service.contact() != service::ServiceState::Contact::Connected)
        return;
    if (m_wanted == m_stored) {
        m_wanted.reset();
        return;
    }
    m_isSending = true;
    m_hasNews = false;
    m_client.setAutoConnect(*m_wanted).then(
        this, [this, sent = *m_wanted](const Result<Done, service::CallError> &result) {
            m_isSending = false;
            if (!result) {
                qCWarning(log).noquote()
                    << "Changing auto-connect of the service failed:" << result.error().message;
                return;
            }
            if (!m_hasNews)
                m_stored = sent;
            else if (m_stored != sent)
                m_stored.reset();
            if (m_wanted == sent)
                m_wanted.reset();
            sendWanted();
        });
}

} // namespace krtek::app
