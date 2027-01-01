// SPDX-License-Identifier: GPL-3.0-or-later
// What is said about the rules for local networks. The wording is that of Android.
#pragma once

#include "catalog.h"
#include "private-networks/types.h"

namespace krtek::networks {

// The line above the rules, or empty until the service has reported.
QString forwardingText(const Policy &policy, const std::optional<LocalStatus> &status,
                       const Catalog &catalog);
// What the user has to know about leaving a local network, or empty.
QString localGuardText(LocalGuard guard, const Catalog &catalog);
// The body of "Enable local network rules?", in paragraphs.
QString enableRulesText(const std::optional<LocalStatus> &status, const Catalog &catalog);

// Without a status the service has not said anything about the rule yet.
QString ruleStateText(const std::optional<RuleStatus> &status, const Catalog &catalog);
// In place of that, for a rule that is damaged.
QString damagedRuleText(bool canOnlyBeDeleted, const Catalog &catalog);
QString ruleName(const LocalRule &rule, const Catalog &catalog);
// "Wi-Fi: Burrow", or that any network will do.
QString ruleNetworkText(const LocalRule &rule, const Catalog &catalog);
// "Home - Wi-Fi: Burrow", for choosing a rule.
QString ruleLabel(const LocalRule &rule, const Catalog &catalog);

// Why "Use connected Wi-Fi" has not filled in a name.
enum class WifiRequestProblem {
    PermissionMissing,
    LocationOff,
    NotOnWifi,
    MultipleWifi,
    Pending,
    TimedOut,
    TooManyNames,
};
WifiRequestProblem wifiRequestProblem(WifiUnknown reason);
QString wifiRequestText(WifiRequestProblem problem, const Catalog &catalog);

} // namespace krtek::networks
