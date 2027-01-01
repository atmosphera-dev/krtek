// SPDX-License-Identifier: GPL-3.0-or-later
// What the settings of the private networks may contain, and how one thing in them is changed.
#pragma once

#include "private-networks/types.h"

namespace krtek::networks {

inline constexpr int maxTunnels = 1;
inline constexpr int maxRules = 64;
inline constexpr int maxRuleNameLength = 64;
inline constexpr int maxRangesPerRule = 32;
inline constexpr int maxWifiNamesPerRule = 16;

// Without the empty fields, which are only there to be typed in.
QStringList filledTexts(QStringList texts);

enum class PolicyFault {
    TooManyTunnels,
    TooManyRules,
    DuplicateRule,
    NameTooLong,
    TooManyRanges,
    TooManyWifiNames,
    EnabledRuleWithoutRanges,
    InvalidSplitDns,
    InvalidConditions,
    InvalidRange,
    RangeUsedTwice, // by the tunnel and a local rule
};

// These are the rules of the service, see mullvad-types/src/settings/local_network_access.rs.
//
// What it would refuse if `policy` took the place of `saved`. Whatever is damaged there already, and is the
// same in `policy` or only off now, is no fault: one damaged entry must not lock the rest.
std::optional<PolicyFault> replacementFault(const Policy &policy, const Policy &saved);
// Of a rule by itself.
std::optional<PolicyFault> ruleFault(const LocalRule &rule);
// Of a stored rule. The service keeps such a rule off, and blocks its ranges if it is on.
std::optional<PolicyFault> ruleFault(const QList<LocalRule> &rules, qsizetype index);
// Of the tunnel, or that there are several. It doesn't run then, and its ranges stay blocked. AmneziaWG
// settings that can't be used are another one, but only the service can tell.
std::optional<PolicyFault> tunnelFault(const Policy &policy);
bool isSplitDnsDamaged(const Policy &policy);

// Only in a damaged file: nothing in this rule is wrong, but there are too many, or its id already means an
// earlier one.
bool canOnlyBeDeleted(const QList<LocalRule> &rules, qsizetype index);
// The same: another rule has this id, too.
bool hasTwin(const QList<LocalRule> &rules, const QString &id);
// Names a rule in a list. The id, or something longer while several have it.
QString ruleKey(const QList<LocalRule> &rules, qsizetype index);
std::optional<LocalRule> ruleWithKey(const QList<LocalRule> &rules, const QString &key);

enum class PolicyCondition {
    Loading,         // nothing was read from the service yet
    Unreadable,      // stored settings that this app doesn't understand: nothing may be changed
    SplitDnsInvalid, // split DNS is wrong, and its editor can repair it. The rest works
    Ready,
};

// `isRead`: the service has been asked. Without a policy, it can't be understood.
PolicyCondition policyCondition(bool isRead, const std::optional<Policy> &policy);
// Whether everything except split DNS can be changed.
bool canChangePolicy(PolicyCondition condition);

// Today there is one tunnel. More than one is not something this app can show.
std::optional<Tunnel> tunnelOf(const Policy &policy);
// Not when it was imported again: that can be another server, and has other keys.
bool isSameTunnel(const std::optional<Tunnel> &a, const std::optional<Tunnel> &b);
// As on Android, a tunnel that has to be imported again can be turned off, but not on.
bool canSwitchTunnel(const Tunnel &tunnel, const std::optional<TunnelStatus> &status);

// The first one with this id, as in the service.
std::optional<LocalRule> ruleOf(const Policy &policy, const std::optional<QString> &id);

// Whether split DNS is not what the user has set up. Its page says why.
bool splitDnsNeedsAttention(PolicyCondition condition, const SplitDnsReport &report);
bool hasSplitDnsSettings(const Policy &policy);
// Split DNS can only be set up with something to send the questions through.
bool hasSplitDnsConnection(const Policy &policy);

// What the user can change in the tunnel. The rest stays as it is.
struct TunnelChange {
    std::optional<bool> enabled{};
    std::optional<bool> throughMullvad{};
    std::optional<QStringList> routedRanges{};
    std::optional<Conditions> conditions{};
};
// The same policy when there is no tunnel.
Policy withTunnel(const Policy &policy, const TunnelChange &change);

// Adds or replaces a rule. Nothing when the stored rule is no longer the one that the user was shown
// (`original`), or when the id of a new rule is taken.
std::optional<Policy> withRule(const Policy &policy, const std::optional<LocalRule> &original,
                               const LocalRule &rule);
// Nothing when there is no such rule. If several have its id, only the one that looks like `rule` goes.
// `hadTwin`: that was so when the user was asked. If one is left, it can be the other one.
std::optional<Policy> withoutRule(const Policy &policy, const LocalRule &rule,
                                  bool hadTwin = false);
// How many rules have the id of this one, and how many of them also look like it.
struct RuleCopies {
    qsizetype withId = 1;
    qsizetype alike = 1;
};
RuleCopies copiesOf(const QList<LocalRule> &rules, const LocalRule &rule);
// The service stores a range or a Wi-Fi name that a rule has twice only once.
bool sameRule(const std::optional<LocalRule> &a, const std::optional<LocalRule> &b);

} // namespace krtek::networks
