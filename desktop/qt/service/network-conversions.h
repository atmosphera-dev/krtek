// SPDX-License-Identifier: GPL-3.0-or-later
// The WireGuard tunnel, the rules for local networks, split DNS and the tools.
//
// What the service says about a failed call can describe what was sent. So only the code counts here,
// and only the words of these enums leave this file.
#pragma once

#include "call-error.h"
#include "private-networks/types.h"
#include "result.h"
#include "rpc-types.h"

namespace krtek::service {

// Nothing for settings that this version doesn't understand. The peer's public key and the reference
// to the stored keys are left out: importId is only a hash of the latter.
std::optional<networks::Policy> readPolicy(const rpc::LocalNetworkAccess &policy, quint64 snapshot);

// The stored settings with the user's changes. All that the app doesn't see or may not change stays
// as it is stored, also what a newer service has added. A conflict if a tunnel isn't stored, and not
// supported if an older service would lose some of the conditions.
Result<rpc::LocalNetworkAccess, networks::PolicyError>
writePolicy(const rpc::LocalNetworkAccess &stored, const networks::Policy &policy);

// Nothing for a status that says nothing usable. The last one stays then.
std::optional<networks::TunnelStatus> readTunnelStatus(const rpc::HomeTunnelStatus &status);

// "Not available" for a status that this version doesn't understand. Its revision still counts, so
// that an older one can't replace it.
networks::LocalStatus readLocalStatus(const rpc::LocalNetworkStatus &status);

rpc::HomeImportRequest writeImportText(const QByteArray &utf8);
rpc::HomeImportRequest writeManualImport(const networks::ManualTunnel &tunnel);
rpc::HomeImportConfirm writeConfirmation(const networks::ImportConfirmation &confirmation);
Result<networks::ImportPreview, networks::ImportError>
readImportResult(const rpc::HomeImportResult &result);

networks::Route readRoute(const rpc::ToolRouteInfo &route);
QList<networks::DnsAnswer> readDnsAnswers(const rpc::DnsCheckResponse &response);

networks::PolicyError policyError(const CallError &error);
networks::DeleteTunnelError deleteTunnelError(const CallError &error);
networks::ImportError importError(const CallError &error);
networks::ToolError toolError(const CallError &error);

// What the refusal of an empty request says about whether the service knows the call.
networks::Supported supportFromRefusal(const CallError &error);

} // namespace krtek::service
