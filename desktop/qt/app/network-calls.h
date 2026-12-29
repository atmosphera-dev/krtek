// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/import-session.h"
#include "service-state.h"
#include "tools/pinger.h"

namespace krtek::app {

// What imports and tools need, from the service and from this computer.
class NetworkCalls : public QObject, public networks::ImportCalls, public tools::ToolCalls {
    Q_OBJECT

public:
    // `pingProgram` sends one packet. `patience`: how long to wait for a service that is away.
    NetworkCalls(service::DaemonClient &client, const service::ServiceState &service,
                 const QString &pingProgram,
                 std::chrono::milliseconds patience = std::chrono::seconds(10),
                 QObject *parent = nullptr);

    bool canImport() const override;
    // In another thread, because a file can be on a slow network.
    ImportCalls::Answer<networks::SecretBytes> readFile(const QString &path) override;
    ImportCalls::Answer<networks::ImportPreview>
    previewImport(const networks::SecretBytes &utf8) override;
    ImportCalls::Answer<networks::ImportPreview>
    previewManualImport(const networks::SecretTunnel &typed) override;
    ImportCalls::Answer<Done>
    confirmImport(const networks::ImportConfirmation &confirmation) override;
    ImportCalls::Answer<Done> cancelImport(const QString &draftId) override;
    QFuture<bool> serviceIsBack() override;

    ToolCalls::Answer<networks::Route> inspectPingRoute(const QString &address) override;
    ToolCalls::Answer<QList<networks::DnsAnswer>> runDnsCheck(const QString &domain) override;
    // Asks for the route once more right before. Nothing is sent to a blocked address, for a service that
    // doesn't know the question, or on the word of a former connection.
    QFuture<tools::PingProbe> ping(const QString &address) override;
    void stopPing() override;

private:
    service::DaemonClient &m_client;
    const service::ServiceState &m_service;
    tools::Pinger m_pinger;
    const std::chrono::milliseconds m_patience;
    quint64 m_lastPing = 0;
};

} // namespace krtek::app
