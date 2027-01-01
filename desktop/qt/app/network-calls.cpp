// SPDX-License-Identifier: GPL-3.0-or-later
#include "network-calls.h"

#include "qr-code.h"

#include <QThreadPool>

namespace krtek::app {

using networks::ImportContents;
using networks::ImportError;
using networks::ImportPreview;

NetworkCalls::NetworkCalls(service::DaemonClient &client, const service::ServiceState &service,
                           const QString &pingProgram, std::chrono::milliseconds patience,
                           QObject *parent)
    : QObject(parent), m_client(client), m_service(service), m_pinger(pingProgram),
      m_patience(patience) {}

bool NetworkCalls::canImport() const {
    return m_service.networks().support.importTunnel != networks::Supported::No;
}

networks::ImportCalls::Answer<networks::SecretBytes> NetworkCalls::readFile(const QString &path) {
    const auto promise = std::make_shared<QPromise<ImportContents>>();
    promise->start();
    QThreadPool::globalInstance()->start([promise, path] {
        promise->addResult(networks::readImportFile(path, readQrCode));
        promise->finish();
    });
    return promise->future();
}

// The secret stays until the answer is there: it is overwritten in place, also in the message.
networks::ImportCalls::Answer<ImportPreview>
NetworkCalls::previewImport(const networks::SecretBytes &utf8) {
    return m_client.previewImport(utf8.bytes())
        .then([utf8](const Result<ImportPreview, ImportError> &result) { return result; });
}

networks::ImportCalls::Answer<ImportPreview>
NetworkCalls::previewManualImport(const networks::SecretTunnel &typed) {
    return m_client.previewManualImport(typed.tunnel())
        .then([typed](const Result<ImportPreview, ImportError> &result) { return result; });
}

networks::ImportCalls::Answer<Done>
NetworkCalls::confirmImport(const networks::ImportConfirmation &confirmation) {
    return m_client.confirmImport(confirmation);
}

networks::ImportCalls::Answer<Done> NetworkCalls::cancelImport(const QString &draftId) {
    return m_client.cancelImport(draftId);
}

QFuture<bool> NetworkCalls::serviceIsBack() {
    // Whoever hears of a lost connection hears it without one.
    if (m_client.isConnected())
        return QtFuture::makeReadyValueFuture(false);
    const auto promise = std::make_shared<QPromise<bool>>();
    promise->start();
    auto *waiting = new QTimer(this);
    const auto finish = [this, promise, waiting](bool isBack) {
        m_service.disconnect(waiting);
        waiting->stop();
        waiting->deleteLater();
        promise->addResult(isBack);
        promise->finish();
    };
    connect(&m_service, &service::ServiceState::connected, waiting, [finish] { finish(true); });
    connect(waiting, &QTimer::timeout, waiting, [finish] { finish(false); });
    waiting->setSingleShot(true);
    waiting->start(m_patience);
    return promise->future();
}

tools::ToolCalls::Answer<networks::Route> NetworkCalls::inspectPingRoute(const QString &address) {
    return m_client.inspectPingRoute(address);
}

tools::ToolCalls::Answer<QList<networks::DnsAnswer>>
NetworkCalls::runDnsCheck(const QString &domain) {
    return m_client.runDnsCheck(domain);
}

QFuture<tools::PingProbe> NetworkCalls::ping(const QString &address) {
    const auto send = [this, address, number = ++m_lastPing, era = m_client.era()](
                          const Result<networks::Route, networks::ToolError> &route) {
        const bool isAllowed = route ? route.value().kind != networks::RouteKind::Blocked
                                     : route.error() != networks::ToolError::Unsupported;
        const bool isCurrent =
            number == m_lastPing && m_client.isConnected() && era == m_client.era();
        return isAllowed && isCurrent ? m_pinger.send(address)
                                      : QtFuture::makeReadyValueFuture(tools::PingProbe());
    };
    return m_client.inspectPingRoute(address).then(this, send).unwrap();
}

void NetworkCalls::stopPing() {
    ++m_lastPing;
    m_pinger.stop();
}

} // namespace krtek::app
