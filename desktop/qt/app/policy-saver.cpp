// SPDX-License-Identifier: GPL-3.0-or-later
#include "policy-saver.h"

#include <utility>

namespace krtek::app {

PolicySaver::PolicySaver(service::DaemonClient &client, const service::ServiceState &service,
                         Navigation &navigation, std::chrono::milliseconds patience,
                         QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_navigation(navigation) {
    m_waiting.setSingleShot(true);
    m_waiting.setInterval(patience);
    connect(&m_waiting, &QTimer::timeout, this, [this] { finishReading({}); });
    connect(&service, &service::ServiceState::connected, this, [this] {
        if (m_waiting.isActive())
            readAgain();
    });
}

bool PolicySaver::save(const networks::Policy &shown, networks::PrepareChange prepare,
                       Finished finished) {
    if (isSaving())
        return false;
    m_change.emplace(shown, std::move(prepare));
    m_finished = std::move(finished);
    m_keptPage = m_navigation.keepPage();
    emit isSavingChanged();
    goOn();
    return true;
}

void PolicySaver::goOn() {
    using Step = networks::PolicyChange::Step;
    if (m_change->next() == Step::Save)
        return sendChange();
    if (m_change->next() == Step::Read) {
        m_waiting.start();
        return readAgain();
    }
    const auto change = *std::exchange(m_change, std::nullopt);
    const auto finished = std::exchange(m_finished, nullptr);
    m_keptPage.reset();
    finished(change);
    emit isSavingChanged();
}

void PolicySaver::sendChange() {
    m_era = m_client.era();
    m_client.setPolicy(m_change->policy())
        .then(this, [this](const Result<Done, networks::PolicyError> &result) {
            m_change->saved(result);
            goOn();
        });
}

// Asks the service for its settings, and again whenever it comes back. The answer waits until everything
// has been read, because a page may close as soon as it has the answer.
void PolicySaver::readAgain() {
    if (m_service.contact() != service::ServiceState::Contact::Connected)
        return;
    m_client.getSettings().then(
        this, [this](const Result<settings::Settings, service::CallError> &result) {
            if (result && m_waiting.isActive())
                finishReading({.policy = result.value().privateNetworks,
                               .unreadable = !result.value().privateNetworks,
                               .reconnected = m_client.era() != m_era});
        });
}

void PolicySaver::finishReading(const networks::NewestPolicy &newest) {
    m_waiting.stop();
    m_change->read(newest);
    goOn();
}

} // namespace krtek::app
