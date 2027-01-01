// SPDX-License-Identifier: GPL-3.0-or-later
// A rule for local networks while it is edited.
#pragma once

#include "field-rows.h"
#include "private-networks/types.h"

namespace krtek::networks {

// A name that can't be typed keeps its exact bytes until the user changes the field.
struct WifiRow {
    quint64 id = 0;
    QString text{};
    std::optional<WifiName> exactName{};
};
WifiRow wifiRow(const WifiName &name);
WifiRow typedWifiRow(const QString &text);
// Nothing if what was typed can't be a name.
std::optional<WifiName> wifiNameOf(const WifiRow &row);

struct RuleDraft {
    QString id{};
    QString name{};
    bool enabled = true;
    QStringList ranges{};
    QList<WifiRow> wifiNames{};
};

RuleDraft newRuleDraft();
RuleDraft ruleDraft(const LocalRule &rule);

// The rule to save, or nothing if a field has to be corrected first.
std::optional<LocalRule> ruleFromDraft(const RuleDraft &draft);
MaybeProblem ruleRangeProblem(const QString &text);
// The network to use instead of the first range that is an address in a network.
std::optional<QString> suggestedRuleRange(const RuleDraft &draft);
// Empty fields that were only opened don't count as a change.
bool sameRuleDraft(const RuleDraft &a, const RuleDraft &b);
// Puts the connected network in the first empty field, or gives nothing when there is no room.
std::optional<QList<WifiRow>> withWifiName(const QList<WifiRow> &rows, const WifiName &name);

} // namespace krtek::networks
