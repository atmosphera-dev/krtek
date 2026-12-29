// SPDX-License-Identifier: GPL-3.0-or-later
// The same tunnel, rule and settings as in test/unit/private-networks/fixtures.ts.
#pragma once

#include "private-networks/types.h"
#include "private-networks/wifi-name.h"

namespace krtek::networks::fixtures {

inline const QString ruleId = QStringLiteral("00000000-0000-0000-0000-000000000001");
inline const QString otherRuleId = QStringLiteral("00000000-0000-0000-0000-000000000002");
inline const QString tunnelId = QStringLiteral("b0b28095-1f34-48e9-b432-7844a81d7ca5");

inline const WifiName burrow = *wifiNameFromText(QStringLiteral("Burrow"));
inline const WifiName shed = *wifiNameFromText(QStringLiteral("Shed"));
// Bytes that aren't text.
inline const WifiName binaryName = QStringLiteral("ff00fe");

inline LocalRule localRule() {
    return {.id = ruleId,
            .name = QStringLiteral("Home"),
            .enabled = true,
            .ranges = {QStringLiteral("192.168.1.0/24")},
            .wifiNames = {burrow}};
}

inline Tunnel wireGuardTunnel() {
    return {.id = tunnelId,
            .importId = QStringLiteral("first-import"),
            .enabled = true,
            .routedRanges = {QStringLiteral("10.0.0.0/24")},
            .allowedIps = {QStringLiteral("192.168.1.1/32"), QStringLiteral("10.0.0.0/24")},
            .addresses = {QStringLiteral("10.0.0.2/32")},
            .endpointHost = QStringLiteral("vpn.example.net"),
            .endpointPort = 51820};
}

inline Policy policyWith(const QList<LocalRule> &rules, const QList<Tunnel> &tunnels = {},
                         const SplitDns &splitDns = {}) {
    return {.snapshot = 1,
            .rules = rules,
            .splitDns = splitDns,
            .tunnels = tunnels,
            .supportsSplitDnsPaths = true};
}

inline ImportPreview importPreview() {
    return {.draftId = QStringLiteral("draft-1"),
            .routedRanges = {QStringLiteral("192.168.0.0/16")},
            .allowedIps = {QStringLiteral("0.0.0.0/0")},
            .addresses = {QStringLiteral("10.8.0.2/32")},
            .endpointHost = QStringLiteral("vpn.example.net"),
            .endpointPort = 51820,
            .dnsServers = {QStringLiteral("10.8.0.1")}};
}

// A copy with something else in it: `with(localRule(), [](auto &rule) { rule.name = ...; })`.
template <typename Value, typename Edit> Value with(Value value, Edit edit) {
    edit(value);
    return value;
}

} // namespace krtek::networks::fixtures
