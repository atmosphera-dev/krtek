// SPDX-License-Identifier: GPL-3.0-or-later
// The conditions that turn the WireGuard tunnel on and off by themselves, while they are edited.
#pragma once

#include "private-networks/types.h"

namespace krtek::networks {

struct ConditionsDraft {
    Conditions conditions{};
    // Typed but not added yet.
    QString wifiText{};
    QString rangeText{};
    MaybeProblem wifiProblem{};
    MaybeProblem rangeProblem{};

    bool operator==(const ConditionsDraft &) const = default;
};

bool hasPendingEntry(const ConditionsDraft &draft);
MaybeProblem conditionsProblem(const ConditionsDraft &draft);

ConditionsDraft withTypedWifiName(ConditionsDraft draft, const QString &text);
ConditionsDraft withTypedRange(ConditionsDraft draft, const QString &text);
// Adds what was typed.
ConditionsDraft addTypedWifiName(const ConditionsDraft &draft);
ConditionsDraft addTypedRange(const ConditionsDraft &draft);
// Adds a known name or range, and leaves alone what was typed.
ConditionsDraft addWifiName(ConditionsDraft draft, const std::optional<WifiName> &name);
ConditionsDraft addRange(ConditionsDraft draft, const QString &text);
ConditionsDraft removeWifiName(ConditionsDraft draft, const WifiName &name);
ConditionsDraft removeRange(ConditionsDraft draft, const QString &range);

enum class NetworkMatch { Match, NoMatch, Unknown, WaitingForNetwork };

struct ConditionsPreview {
    NetworkMatch match = NetworkMatch::NoMatch;
    // Whether WireGuard would run on this network.
    bool connects = true;

    bool operator==(const ConditionsPreview &) const = default;
};
// What the conditions mean on the current network. The service makes the real decision.
ConditionsPreview previewConditions(const Conditions &conditions,
                                    const std::optional<CurrentNetwork> &network);

// The range to offer as a condition. Unlike on Android, a cable counts too.
std::optional<QString> currentSubnet(const std::optional<CurrentNetwork> &network);

} // namespace krtek::networks
