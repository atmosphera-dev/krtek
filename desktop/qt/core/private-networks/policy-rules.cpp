// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/policy-rules.h"

#include "private-networks/ip-range.h"
#include "private-networks/split-dns.h"

#include <QSet>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

using enum PolicyFault;

// The network of a range, spelled in one way.
QString rangeOf(const QString &range) {
    const auto prefix = parsePrefix(range);
    return prefix ? formatCidr(networkContaining(prefix->address, prefix->prefix)) : range;
}

// Whether the second one is the first, as it was or turned off.
template <typename Entry> bool isKept(Entry old, const Entry &entry) {
    if (old == entry)
        return true;
    old.enabled = false;
    return old == entry;
}

std::optional<PolicyFault> ruleReplacementFault(const Policy &policy, const Policy &saved) {
    QList<LocalRule> damaged;
    for (qsizetype i = 0; i < saved.rules.size(); ++i) {
        if (ruleFault(saved.rules, i))
            damaged << saved.rules[i];
    }
    for (qsizetype i = 0; i < policy.rules.size(); ++i) {
        const auto fault = ruleFault(policy.rules, i);
        if (!fault)
            continue;
        const auto old = std::ranges::find_if(
            damaged, [&](const LocalRule &old) { return isKept(old, policy.rules[i]); });
        if (old == damaged.end())
            return fault;
        // Each excuses only one.
        damaged.erase(old);
    }
    return {};
}

// How many there are doesn't matter: saved ones can be more, from before there was a limit, and they work.
bool areValid(const Conditions &conditions) {
    const auto isValid = [&conditions](const ConditionGroup &group) {
        const bool hasName = !group.wifiName.isEmpty();
        const bool hasRange = !group.range.isEmpty();
        return hasName == (group.network == GroupNetwork::Wifi) &&
               (hasRange || group.network != GroupNetwork::Any) &&
               (!hasRange || normalizeIpv4Cidr(group.range) == group.range) &&
               conditions.groups.count(group) == 1;
    };
    return (!conditions.enabled || !conditions.groups.isEmpty()) &&
           std::ranges::all_of(conditions.groups, isValid);
}

bool canBeSaved(const Conditions &conditions) {
    return areValid(conditions) && conditions.groups.size() <= maxConditionGroups;
}

// Each range that the tunnel can't have. One can have both faults, so that each can be put right alone.
QList<std::pair<QString, PolicyFault>> rangeFaults(const Tunnel &tunnel,
                                                   const QList<LocalRule> &rules) {
    QSet<QString> local;
    for (const LocalRule &rule : rules) {
        for (const QString &range : rule.ranges)
            local << rangeOf(range);
    }
    QList<std::pair<QString, PolicyFault>> faults;
    for (const QString &range : tunnel.routedRanges) {
        const RangeResult network = parseNetwork(range);
        const auto *cidr = std::get_if<Cidr>(&network);
        if (!cidr || cidr->prefix == 0)
            faults << std::pair(range, InvalidRange);
        // It is reserved, also if it isn't written properly.
        if (local.contains(rangeOf(range)))
            faults << std::pair(range, RangeUsedTwice);
    }
    return faults;
}

std::optional<PolicyFault> tunnelReplacementFault(const Policy &policy, const Policy &saved) {
    if (policy.tunnels.size() > std::max<qsizetype>(maxTunnels, saved.tunnels.size()))
        return TooManyTunnels;
    for (const Tunnel &tunnel : policy.tunnels) {
        // A damaged part can stay as it is, but the tunnel can't be turned on with it.
        const auto old = std::ranges::find_if(saved.tunnels, [&tunnel](const Tunnel &old) {
            return old.id == tunnel.id && (old.enabled || !tunnel.enabled);
        });
        const bool isOld = old != saved.tunnels.end();
        if (!canBeSaved(tunnel.conditions) && !(isOld && old->conditions == tunnel.conditions))
            return InvalidConditions;
        const auto before =
            isOld ? rangeFaults(*old, saved.rules) : decltype(rangeFaults({}, {}))();
        for (const auto &fault : rangeFaults(tunnel, policy.rules)) {
            if (!before.contains(fault))
                return fault.second;
        }
    }
    return {};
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

std::optional<PolicyFault> replacementFault(const Policy &policy, const Policy &saved) {
    if (const auto fault = ruleReplacementFault(policy, saved))
        return fault;
    const bool keepsSplitDns = isSplitDnsDamaged(saved) && isKept(saved.splitDns, policy.splitDns);
    if (isSplitDnsDamaged(policy) && !keepsSplitDns)
        return InvalidSplitDns;
    return tunnelReplacementFault(policy, saved);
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

std::optional<PolicyFault> ruleFault(const QList<LocalRule> &rules, qsizetype index) {
    if (index >= maxRules)
        return TooManyRules;
    return canOnlyBeDeleted(rules, index) ? std::optional(DuplicateRule) : ruleFault(rules[index]);
}

std::optional<PolicyFault> tunnelFault(const Policy &policy) {
    if (policy.tunnels.size() > maxTunnels)
        return TooManyTunnels;
    for (const Tunnel &tunnel : policy.tunnels) {
        if (!areValid(tunnel.conditions))
            return InvalidConditions;
        if (const auto faults = rangeFaults(tunnel, policy.rules); !faults.isEmpty())
            return faults.first().second;
    }
    return {};
}

bool isSplitDnsDamaged(const Policy &policy) {
    return splitDnsFault(policy.splitDns, policy.rules, policy.tunnels).has_value();
}

bool canOnlyBeDeleted(const QList<LocalRule> &rules, qsizetype index) {
    const auto first = std::ranges::find(rules, rules[index].id, &LocalRule::id);
    return index >= maxRules || std::distance(rules.begin(), first) < index;
}

bool hasTwin(const QList<LocalRule> &rules, const QString &id) {
    return std::ranges::count(rules, id, &LocalRule::id) > 1;
}

// With how many there are, so that none of the others keeps its key when one of them goes.
QString ruleKey(const QList<LocalRule> &rules, qsizetype index) {
    const QString &id = rules[index].id;
    const auto all = std::ranges::count(rules, id, &LocalRule::id);
    if (all == 1)
        return id;
    const auto before = std::count_if(rules.begin(), rules.begin() + index,
                                      [&id](const LocalRule &rule) { return rule.id == id; });
    return u"%1#%2#%3"_s.arg(id).arg(all).arg(before);
}

std::optional<LocalRule> ruleWithKey(const QList<LocalRule> &rules, const QString &key) {
    for (qsizetype i = 0; i < rules.size(); ++i) {
        if (ruleKey(rules, i) == key)
            return rules[i];
    }
    return {};
}

PolicyCondition policyCondition(bool isRead, const std::optional<Policy> &policy) {
    if (!isRead)
        return PolicyCondition::Loading;
    if (!policy)
        return PolicyCondition::Unreadable;
    return isSplitDnsDamaged(*policy) ? PolicyCondition::SplitDnsInvalid : PolicyCondition::Ready;
}

bool canChangePolicy(PolicyCondition condition) {
    return condition == PolicyCondition::Ready || condition == PolicyCondition::SplitDnsInvalid;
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
    return status ? SplitDnsReport{status->splitDns, status->blockedDns, status->splitDnsAnswers}
                  : SplitDnsReport();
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

std::optional<Policy> withoutRule(const Policy &policy, const LocalRule &rule, bool hadTwin) {
    qsizetype withId = -1;
    qsizetype similar = -1;
    qsizetype same = -1;
    for (qsizetype i = 0; i < policy.rules.size(); ++i) {
        const LocalRule &stored = policy.rules[i];
        if (stored.id != rule.id)
            continue;
        withId = i;
        similar = sameRule(stored, rule) ? i : similar;
        same = stored == rule ? i : same;
    }
    const qsizetype shown = same >= 0 ? same : similar;
    const qsizetype gone = hadTwin || hasTwin(policy.rules, rule.id) ? shown : withId;
    if (gone < 0)
        return {};
    Policy changed = policy;
    changed.rules.removeAt(gone);
    return changed;
}

RuleCopies copiesOf(const QList<LocalRule> &rules, const LocalRule &rule) {
    return {.withId = std::ranges::count(rules, rule.id, &LocalRule::id),
            .alike = std::ranges::count_if(
                rules, [&rule](const LocalRule &stored) { return sameRule(stored, rule); })};
}

bool sameRule(const std::optional<LocalRule> &a, const std::optional<LocalRule> &b) {
    return withoutDoubles(a) == withoutDoubles(b);
}

} // namespace krtek::networks
