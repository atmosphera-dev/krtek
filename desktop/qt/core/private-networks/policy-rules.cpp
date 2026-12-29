// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/policy-rules.h"

#include "private-networks/split-dns.h"

#include <QSet>

#include <algorithm>

namespace krtek::networks {
namespace {

using enum PolicyFault;

bool hasRepairableSplitDns(const Policy &policy) {
    Policy without = policy;
    without.splitDns = {};
    return policyFault(policy) && !policyFault(without);
}

std::optional<LocalRule> withoutDoubles(std::optional<LocalRule> rule) {
    if (rule) {
        rule->ranges.removeDuplicates();
        rule->wifiNames.removeDuplicates();
    }
    return rule;
}

} // namespace

QStringList filledTexts(QStringList texts) {
    texts.removeAll(QString());
    return texts;
}

std::optional<PolicyFault> policyFault(const Policy &policy) {
    if (policy.tunnels.size() > maxTunnels)
        return TooManyTunnels;
    if (policy.rules.size() > maxRules)
        return TooManyRules;
    QSet<QString> ids;
    for (const LocalRule &rule : policy.rules)
        ids << rule.id;
    if (ids.size() != policy.rules.size())
        return DuplicateRule;
    for (const LocalRule &rule : policy.rules) {
        if (const auto fault = ruleFault(rule))
            return fault;
    }
    return splitDnsFault(policy.splitDns, policy.rules, policy.tunnels)
               ? std::optional(InvalidSplitDns)
               : std::nullopt;
}

std::optional<PolicyFault> ruleFault(const LocalRule &rule) {
    // Counts characters like the service does, so an emoji is one.
    if (rule.name.toUcs4().size() > maxRuleNameLength)
        return NameTooLong;
    if (rule.ranges.size() > maxRangesPerRule)
        return TooManyRanges;
    if (rule.wifiNames.size() > maxWifiNamesPerRule)
        return TooManyWifiNames;
    return rule.enabled && rule.ranges.isEmpty() ? std::optional(EnabledRuleWithoutRanges)
                                                 : std::nullopt;
}

PolicyCondition policyCondition(bool isRead, const std::optional<Policy> &policy) {
    if (!isRead)
        return PolicyCondition::Loading;
    if (!policy)
        return PolicyCondition::Unreadable;
    if (!policyFault(*policy))
        return PolicyCondition::Ready;
    return hasRepairableSplitDns(*policy) ? PolicyCondition::SplitDnsInvalid
                                          : PolicyCondition::Invalid;
}

std::optional<Tunnel> tunnelOf(const Policy &policy) {
    return policy.tunnels.size() == 1 ? std::optional(policy.tunnels.first()) : std::nullopt;
}

bool isSameTunnel(const std::optional<Tunnel> &a, const std::optional<Tunnel> &b) {
    return a && b && a->id == b->id && a->importId == b->importId;
}

bool canSwitchTunnel(const Tunnel &tunnel, const std::optional<TunnelStatus> &status) {
    return tunnel.enabled || !status || status->phase != TunnelPhase::KeysUnavailable;
}

std::optional<LocalRule> ruleOf(const Policy &policy, const std::optional<QString> &id) {
    const auto rule = std::ranges::find_if(
        policy.rules, [&id](const LocalRule &rule) { return id && rule.id == *id; });
    return rule == policy.rules.end() ? std::nullopt : std::optional(*rule);
}

SplitDnsReport splitDnsReport(const std::optional<LocalStatus> &status) {
    return status ? SplitDnsReport{status->splitDns, status->blockedDns} : SplitDnsReport();
}

bool splitDnsNeedsAttention(PolicyCondition condition, const SplitDnsReport &report) {
    return !report.blocked.isEmpty() || condition == PolicyCondition::Unreadable ||
           condition == PolicyCondition::SplitDnsInvalid ||
           report.state == SplitDnsState::PortInUse || report.state == SplitDnsState::Failed;
}

bool hasSplitDnsSettings(const Policy &policy) {
    return policy.splitDns != SplitDns();
}

bool hasSplitDnsConnection(const Policy &policy) {
    return !policy.rules.isEmpty() || !policy.tunnels.isEmpty();
}

Policy withTunnel(const Policy &policy, const TunnelChange &change) {
    if (!tunnelOf(policy))
        return policy;
    Policy changed = policy;
    Tunnel &tunnel = changed.tunnels.first();
    tunnel.enabled = change.enabled.value_or(tunnel.enabled);
    tunnel.throughMullvad = change.throughMullvad.value_or(tunnel.throughMullvad);
    tunnel.routedRanges = change.routedRanges.value_or(tunnel.routedRanges);
    tunnel.conditions = change.conditions.value_or(tunnel.conditions);
    return changed;
}

std::optional<Policy> withRule(const Policy &policy, const std::optional<LocalRule> &original,
                               const LocalRule &rule) {
    if (!sameRule(ruleOf(policy, rule.id), original))
        return {};
    Policy changed = policy;
    const auto place = std::ranges::find(changed.rules, rule.id, &LocalRule::id);
    if (place == changed.rules.end())
        changed.rules << rule;
    else
        *place = rule;
    return changed;
}

Policy withoutRule(const Policy &policy, const QString &id) {
    Policy changed = policy;
    changed.rules.removeIf([&id](const LocalRule &rule) { return rule.id == id; });
    return changed;
}

bool sameRule(const std::optional<LocalRule> &a, const std::optional<LocalRule> &b) {
    return withoutDoubles(a) == withoutDoubles(b);
}

} // namespace krtek::networks
