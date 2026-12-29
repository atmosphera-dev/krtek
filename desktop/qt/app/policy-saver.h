// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "navigation.h"
#include "private-networks/policy-access.h"
#include "service-state.h"

#include <chrono>

namespace krtek::app {

// Saves changes of the private networks, one after the other. The page stays open meanwhile, also when
// the service goes away. How a change is repeated is decided by `networks::PolicyChange`.
class PolicySaver : public networks::PolicyAccess {
    Q_OBJECT

public:
    PolicySaver(service::DaemonClient &client, const service::ServiceState &service,
                Navigation &navigation,
                std::chrono::milliseconds patience = std::chrono::seconds(10),
                QObject *parent = nullptr);

    bool isSaving() const { return m_change.has_value(); }

    bool isRead() const override { return m_isRead; }
    const std::optional<networks::Policy> &policy() const override;
    void save(const networks::Policy &shown, networks::PrepareChange prepare,
              Finished finished) override;
    void deleteTunnel(const networks::Policy &shown, networks::PrepareChange prepare,
                      Finished finished) override;
    std::shared_ptr<void> keepPage() override { return m_navigation.keepPage(); }

signals:
    void isSavingChanged();

private:
    using Answer = QFuture<Result<Done, networks::PolicyError>>;
    using Send = Answer (PolicySaver::*)(const networks::Policy &);
    struct Request {
        networks::Policy shown;
        networks::PrepareChange prepare;
        Send send;
        Finished finished;
    };

    Answer sendPolicy(const networks::Policy &policy);
    Answer sendDeletion(const networks::Policy &policy);
    void add(const Request &request);
    void startNext();
    void goOn();
    void sendChange();
    void readAgain();
    void finishReading(const networks::NewestPolicy &newest);

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    Navigation &m_navigation;

    bool m_isRead = false;
    QList<Request> m_waitingRequests;
    // The one that is being saved.
    std::optional<networks::PolicyChange> m_change;
    Send m_send = nullptr;
    Finished m_finished;
    std::shared_ptr<void> m_keptPage;
    // The connection that the change was sent over.
    quint64 m_era = 0;
    // Runs while the settings are read again, and until the service has come back for that.
    QTimer m_waiting;
};

} // namespace krtek::app
