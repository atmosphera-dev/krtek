// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "navigation.h"
#include "private-networks/policy-change.h"
#include "service-state.h"

#include <chrono>

namespace krtek::app {

// Saves changes of the private networks, one at a time. The page stays open meanwhile, also when the
// service goes away. How a change is repeated is decided by `networks::PolicyChange`.
class PolicySaver : public QObject {
    Q_OBJECT

public:
    using Finished = std::function<void(const networks::PolicyChange &)>;

    PolicySaver(service::DaemonClient &client, const service::ServiceState &service,
                Navigation &navigation,
                std::chrono::milliseconds patience = std::chrono::seconds(10),
                QObject *parent = nullptr);

    bool isSaving() const { return m_change.has_value(); }
    // `shown` are the settings that the user has changed. False while another change is being saved.
    bool save(const networks::Policy &shown, networks::PrepareChange prepare, Finished finished);

signals:
    void isSavingChanged();

private:
    void goOn();
    void sendChange();
    void readAgain();
    void finishReading(const networks::NewestPolicy &newest);

    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    Navigation &m_navigation;

    std::optional<networks::PolicyChange> m_change;
    Finished m_finished;
    std::shared_ptr<void> m_keptPage;
    // The connection that the change was sent over.
    quint64 m_era = 0;
    // Runs while the settings are read again, and until the service has come back for that.
    QTimer m_waiting;
};

} // namespace krtek::app
