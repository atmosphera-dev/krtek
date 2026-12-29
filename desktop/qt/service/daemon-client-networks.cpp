// SPDX-License-Identifier: GPL-3.0-or-later
// The calls about the private networks and the tools.
#include "daemon-client-calls.h"
#include "network-conversions.h"

namespace krtek::service {
namespace {

using networks::ImportError;
using networks::ImportPreview;
using networks::Supported;
using networks::ToolError;

bool saysUnsupported(const ImportError &error) {
    return error.problem == networks::ImportProblem::Unsupported;
}
bool saysUnsupported(ToolError error) {
    return error == ToolError::Unsupported;
}

} // namespace

// Tells the others what a real call shows about the service: a success that it knows the call, a
// refusal as unsupported that it doesn't. Any other error says nothing. An answer always belongs to
// the present connection, since those of a lost one never arrive.
template <typename Value, typename Error>
DaemonClient::Answer<Value, Error> DaemonClient::learn(NetworkFeature feature,
                                                       Answer<Value, Error> answer) {
    return answer.then(this, [this, feature](const Result<Value, Error> &result) {
        if (result || saysUnsupported(result.error()))
            emit supportSeen(feature, result.isOk());
        return result;
    });
}

DaemonClient::Answer<networks::TunnelStatus> DaemonClient::getTunnelStatus() {
    return m_calls->askFor<rpc::HomeTunnelStatus>(&Management::GetHomeTunnelStatus, Empty(),
                                                  readTunnelStatus);
}

DaemonClient::Answer<networks::LocalStatus> DaemonClient::getLocalStatus() {
    return m_calls->askFor<rpc::LocalNetworkStatus>(
        &Management::GetLocalNetworkStatus, Empty(), [](const rpc::LocalNetworkStatus &status) {
            return std::optional(readLocalStatus(status));
        });
}

DaemonClient::Answer<Done, networks::PolicyError>
DaemonClient::setPolicy(const networks::Policy &policy) {
    using Outcome = Result<Done, networks::PolicyError>;
    if (!isConnected())
        return Calls::answer<Outcome>(networks::PolicyError::Failed);
    const auto update = m_calls->policies.update(policy);
    if (!update)
        return Calls::answer<Outcome>(networks::PolicyError::Conflict);
    return m_calls->tell(&Management::SetLocalNetworkAccess, *update, policyError);
}

DaemonClient::Answer<Done, networks::DeleteTunnelError>
DaemonClient::deleteTunnel(quint64 snapshot) {
    using Outcome = Result<Done, networks::DeleteTunnelError>;
    if (!isConnected())
        return Calls::answer<Outcome>(networks::DeleteTunnelError::Failed);
    const auto expected = m_calls->policies.expected(snapshot);
    if (!expected)
        return Calls::answer<Outcome>(networks::DeleteTunnelError::Conflict);
    rpc::DeleteHomeTunnelRequest request;
    request.setExpected(*expected);
    return m_calls->tell(&Management::DeleteHomeTunnel, request, deleteTunnelError);
}

DaemonClient::Answer<ImportPreview, ImportError>
DaemonClient::previewImport(const QByteArray &utf8) {
    return learn(NetworkFeature::ImportTunnel,
                 m_calls->ask<rpc::HomeImportResult>(&Management::PreviewHomeImport,
                                                     writeImportText(utf8), readImportResult,
                                                     importError));
}

DaemonClient::Answer<ImportPreview, ImportError>
DaemonClient::previewManualImport(const networks::ManualTunnel &tunnel) {
    return learn(NetworkFeature::ImportTunnel,
                 m_calls->ask<rpc::HomeImportResult>(&Management::PreviewHomeImport,
                                                     writeManualImport(tunnel), readImportResult,
                                                     importError));
}

DaemonClient::Answer<Done, ImportError>
DaemonClient::confirmImport(const networks::ImportConfirmation &confirmation) {
    return learn(NetworkFeature::ImportTunnel,
                 m_calls->tell(&Management::ConfirmHomeImport, writeConfirmation(confirmation),
                               importError));
}

DaemonClient::Answer<Done, ImportError> DaemonClient::cancelImport(const QString &draftId) {
    rpc::HomeImportDraft draft;
    draft.setId_proto(draftId);
    return m_calls->tell(&Management::CancelHomeImport, draft, importError);
}

DaemonClient::Answer<networks::Route, ToolError>
DaemonClient::inspectPingRoute(const QString &address) {
    rpc::PingRouteRequest request;
    request.setDestination(address);
    return learn(NetworkFeature::Ping,
                 m_calls->ask<rpc::ToolRouteInfo>(
                     &Management::InspectPingRoute, request,
                     [](const rpc::ToolRouteInfo &route) -> Result<networks::Route, ToolError> {
                         return readRoute(route);
                     },
                     toolError));
}

DaemonClient::Answer<QList<networks::DnsAnswer>, ToolError>
DaemonClient::runDnsCheck(const QString &domain) {
    rpc::DnsCheckRequest request;
    request.setDomain(domain);
    return learn(NetworkFeature::DnsCheck,
                 m_calls->ask<rpc::DnsCheckResponse>(
                     &Management::RunDnsCheck, request,
                     [](const rpc::DnsCheckResponse &response)
                         -> Result<QList<networks::DnsAnswer>, ToolError> {
                         return readDnsAnswers(response);
                     },
                     toolError));
}

QFuture<Supported> DaemonClient::probeSupport(NetworkFeature feature) {
    const auto read = [](const Result<Done, Supported> &result) {
        return result ? Supported::Yes : result.error();
    };
    switch (feature) {
    case NetworkFeature::ImportTunnel:
        return m_calls
            ->tell<rpc::HomeImportResult>(&Management::PreviewHomeImport, rpc::HomeImportRequest(),
                                          supportFromRefusal)
            .then(read);
    case NetworkFeature::DeleteTunnel:
        return m_calls
            ->tell(&Management::DeleteHomeTunnel, rpc::DeleteHomeTunnelRequest(),
                   supportFromRefusal)
            .then(read);
    case NetworkFeature::Ping:
        return m_calls
            ->tell<rpc::ToolRouteInfo>(&Management::InspectPingRoute, rpc::PingRouteRequest(),
                                       supportFromRefusal)
            .then(read);
    case NetworkFeature::DnsCheck:
        return m_calls
            ->tell<rpc::DnsCheckResponse>(&Management::RunDnsCheck, rpc::DnsCheckRequest(),
                                          supportFromRefusal)
            .then(read);
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::service
