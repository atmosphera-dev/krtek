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
};

std::optional<PolicyFault> policyFault(const Policy &policy);
std::optional<PolicyFault> ruleFault(const LocalRule &rule);

enum class PolicyCondition {
    Loading,         // nothing was read from the service yet
    Unreadable,      // stored settings that this app doesn't understand: nothing may be changed
    Invalid,         // readable, but the service would refuse any change
    SplitDnsInvalid, // only split DNS is wrong, and its editor can repair it
    Ready,
};

// `isRead`: the service has been asked. Without a policy, it can't be understood.
PolicyCondition policyCondition(bool isRead, const std::optional<Policy> &policy);

// Today there is one tunnel. More than one is not something this app can show.
std::optional<Tunnel> tunnelOf(const Policy &policy);
// Not when it was imported again: that can be another server, and has other keys.
bool isSameTunnel(const std::optional<Tunnel> &a, const std::optional<Tunnel> &b);
// As on Android, a tunnel that has to be imported again can be turned off, but not on.
bool canSwitchTunnel(const Tunnel &tunnel, const std::optional<TunnelStatus> &status);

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
Policy withoutRule(const Policy &policy, const QString &id);
// The service stores a range or a Wi-Fi name that a rule has twice only once.
bool sameRule(const std::optional<LocalRule> &a, const std::optional<LocalRule> &b);

} // namespace krtek::networks
