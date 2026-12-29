// SPDX-License-Identifier: GPL-3.0-or-later
#include "policy-saver.h"

#include <utility>

namespace krtek::app {

PolicySaver::PolicySaver(service::DaemonClient &client, const service::ServiceState &service,
                         Navigation &navigation, std::chrono::milliseconds patience,
                         QObject *parent)
    : PolicyAccess(parent), m_client(client), m_service(service), m_navigation(navigation) {
    m_waiting.setSingleShot(true);
    m_waiting.setInterval(patience);
    connect(&m_waiting, &QTimer::timeout, this, [this] {
        if (m_change->next() == networks::PolicyChange::Step::Save)
            finishSending(networks::PolicyError::Failed);
        else
            finishReading({});
    });
    connect(&service, &service::ServiceState::connected, this, [this] {
        if (!std::exchange(m_isRead, true))
            emit policyChanged();
        if (m_waiting.isActive() && m_change->next() == networks::PolicyChange::Step::Read)
            readAgain();
    });
    connect(&service, &service::ServiceState::settingsChanged, this, &PolicySaver::policyChanged);
}

const std::optional<networks::Policy> &PolicySaver::policy() const {
    return m_service.settings().privateNetworks;
}

void PolicySaver::save(const networks::Policy &shown, networks::PrepareChange prepare,
                       Finished finished) {
    add({shown, std::move(prepare), &PolicySaver::sendPolicy, std::move(finished)});
}

void PolicySaver::deleteTunnel(const networks::Policy &shown, networks::PrepareChange prepare,
                               Finished finished) {
    add({shown, std::move(prepare), &PolicySaver::sendDeletion, std::move(finished)});
}

PolicySaver::Answer PolicySaver::sendPolicy(const networks::Policy &policy) {
    return m_client.setPolicy(policy);
}

PolicySaver::Answer PolicySaver::sendDeletion(const networks::Policy &policy) {
    return m_client.deleteTunnel(policy.snapshot)
        .then([](const Result<Done, networks::DeleteTunnelError> &result) {
            using Outcome = Result<Done, networks::PolicyError>;
            return result ? Outcome(Done()) : Outcome(networks::policyError(result.error()));
        });
}

void PolicySaver::add(const Request &request) {
    m_waitingRequests << request;
    if (!isSaving())
        startNext();
}

void PolicySaver::startNext() {
    const Request request = m_waitingRequests.takeFirst();
    // The changes before it can have moved the settings on.
    const auto &current = policy();
    const bool isOld = current && current->snapshot > request.shown.snapshot;
    m_change.emplace(isOld ? *current : request.shown, request.prepare);
    m_send = request.send;
    m_finished = request.finished;
    m_keptPage = m_navigation.keepPage();
    emit isSavingChanged();
    goOn();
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
    // Until the page has the answer, because it may want to stay longer.
    const auto keptPage = std::exchange(m_keptPage, nullptr);
    finished(change);
    // The next change can have been started just now.
    if (!isSaving() && !m_waitingRequests.isEmpty())
        startNext();
    else
        emit isSavingChanged();
}

void PolicySaver::sendChange() {
    m_era = m_client.era();
    m_waiting.start();
    (this->*m_send)(m_change->policy())
        .then(this,
              [this, question = ++m_question](const Result<Done, networks::PolicyError> &result) {
                  if (question == m_question)
                      finishSending(result);
              });
}

void PolicySaver::finishSending(const Result<Done, networks::PolicyError> &result) {
    m_waiting.stop();
    ++m_question;
    m_change->saved(result);
    goOn();
}

// Asks the service for its settings, and again whenever it comes back. The answer waits until everything
// has been read, because a page may close as soon as it has the answer.
void PolicySaver::readAgain() {
    if (m_service.contact() != service::ServiceState::Contact::Connected)
        return;
    m_client.getSettings().then(
        this, [this, question = ++m_question](
                  const Result<settings::Settings, service::CallError> &result) {
            if (result && question == m_question)
                finishReading({.policy = result.value().privateNetworks,
                               .unreadable = !result.value().privateNetworks,
                               .reconnected = m_client.era() != m_era});
        });
}

void PolicySaver::finishReading(const networks::NewestPolicy &newest) {
    m_waiting.stop();
    ++m_question;
    m_change->read(newest);
    goOn();
}

} // namespace krtek::app
