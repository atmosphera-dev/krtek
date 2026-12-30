// SPDX-License-Identifier: GPL-3.0-or-later
// What saving would do, decided against the current settings. `PolicyChange` prepares a change again
// when the settings have moved on, so each function here changes one thing and keeps the rest. Nothing
// in here saves over a change of the same thing that the user hasn't heard of: that is a conflict.
#pragma once

#include "private-networks/conditions.h"
#include "private-networks/policy-change.h"
#include "private-networks/policy-rules.h"
#include "private-networks/rule-draft.h"
#include "private-networks/split-dns-draft.h"

namespace krtek::networks {

PreparedChange prepareSwitch(const Policy &policy, const Policy &changed);
PreparedChange prepareRulesSwitch(const Policy &policy, bool on);
PreparedChange prepareExcludedAppsSwitch(const Policy &policy, bool skipLocalRules);
// `shown` is the tunnel that the switch belonged to.
PreparedChange prepareTunnelSwitch(const Policy &policy, const Tunnel &shown,
                                   const TunnelChange &change);
PreparedChange prepareSplitDnsSwitch(const Policy &policy, bool on);

// The user confirmed to delete this tunnel, whatever has been switched or edited in it since. Another
// one in its place is a conflict, also after an import that kept the id. The policy of the change is
// the one to delete it from.
PreparedChange prepareTunnelDeletion(const Policy &policy, const Tunnel &confirmed);
// The user confirmed to delete this rule, whatever has been changed in it since. `asked` is how many there
// were then: it goes only once, also if the answer of the service was lost.
PreparedChange prepareRuleDeletion(const Policy &policy, const LocalRule &rule,
                                   const RuleCopies &asked = {});

// `shown` is the tunnel that the editor was opened for, or the one of the last conflict.
PreparedChange prepareRanges(const Policy &policy, const Tunnel &shown, const QStringList &ranges);
PreparedChange prepareConditions(const Policy &policy, const Tunnel &shown,
                                 const ConditionsDraft &draft);
// `original` is the rule that the editor was opened for, or the one of the last conflict. None for a
// new rule, and for one that was deleted since.
PreparedChange prepareRule(const Policy &policy, const std::optional<LocalRule> &original,
                           const RuleDraft &draft);

struct SplitDnsEdit {
    SplitDnsDraft draft{};
    // What was stored when the editor opened, or when it last reported a conflict.
    SplitDnsDraft baseline{};
    // Nothing is stored yet, so saving also turns split DNS on.
    bool isFresh = false;
    // A new rule to save together with the repair of split DNS settings that have no path.
    std::optional<LocalRule> stagedRule{};
    // What was stored in place of that rule when the editor last reported a conflict.
    std::optional<LocalRule> replacedRule{};
};

// `turnOn` is for the switch that found the stored settings incomplete.
SplitDnsEdit openSplitDnsEdit(const Policy &policy, bool turnOn = false,
                              const std::optional<LocalRule> &stagedRule = {});
bool isChanged(const SplitDnsEdit &edit);
// The settings that the editor offers rules and tunnels from. Nothing is a conflict.
std::optional<Policy> withStagedRule(const Policy &policy, const SplitDnsEdit &edit);
PreparedChange prepareSplitDns(const Policy &policy, const SplitDnsEdit &edit);
// After a conflict the user has seen the message, so a second save may replace what is stored.
SplitDnsEdit rebased(SplitDnsEdit edit, const Policy &policy);

} // namespace krtek::networks
