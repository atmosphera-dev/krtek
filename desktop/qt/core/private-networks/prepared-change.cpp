// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/prepared-change.h"

#include "private-networks/routed-ranges.h"

#include <algorithm>

namespace krtek::networks {
namespace {

using Kind = PreparedChange::Kind;

PreparedChange refused(EditorProblem problem) {
    return {.kind = Kind::Refused, .problem = problem};
}

PreparedChange changeTo(const Policy &policy, const Policy &saved) {
    if (const auto fault = replacementFault(policy, saved))
        return refused(fault == PolicyFault::RangeUsedTwice ? EditorProblem::RangeUsedTwice
                                                            : EditorProblem::InvalidRule);
    return {.kind = Kind::Change, .policy = policy};
}

// What is wrong with the first rule with this id.
std::optional<PolicyFault> faultOfRule(const Policy &policy, const QString &id) {
    const auto place = std::ranges::find(policy.rules, id, &LocalRule::id);
    return place == policy.rules.end() ? std::nullopt
                                       : ruleFault(policy.rules, place - policy.rules.begin());
}

// Split DNS uses the first rule with the id. Without it, another one would take its place that nobody has
// chosen, or that looks the same and is damaged, so that the service can't use it.
bool movesSplitDns(const Policy &policy, const Policy &changed, const QString &ruleId) {
    if (!policy.splitDns.enabled || policy.splitDns.localRuleId != ruleId ||
        !ruleOf(changed, ruleId))
        return false;
    return !sameRule(ruleOf(policy, ruleId), ruleOf(changed, ruleId)) ||
           (!faultOfRule(policy, ruleId) && faultOfRule(changed, ruleId));
}

// A damaged rule can have so many doubles that they are what is wrong with it.
bool isStored(const std::optional<LocalRule> &stored, const LocalRule &rule) {
    return stored && (*stored == rule || (sameRule(stored, rule) && !ruleFault(*stored)));
}

std::optional<DnsTunnel> dnsTunnelOf(const Policy &policy) {
    const auto tunnel = tunnelOf(policy);
    return tunnel ? std::optional(dnsTunnel(*tunnel)) : std::nullopt;
}

} // namespace

PreparedChange prepareSwitch(const Policy &policy, const Policy &changed) {
    if (changed == policy)
        return {.kind = Kind::Unchanged};
    return changeTo(changed, policy);
}

PreparedChange prepareRulesSwitch(const Policy &policy, bool on) {
    Policy changed = policy;
    changed.enabled = on;
    return prepareSwitch(policy, changed);
}

PreparedChange prepareExcludedAppsSwitch(const Policy &policy, bool skipLocalRules) {
    Policy changed = policy;
    changed.skipLocalRulesForExcludedApps = skipLocalRules;
    return prepareSwitch(policy, changed);
}

PreparedChange prepareTunnelSwitch(const Policy &policy, const Tunnel &shown,
                                   const TunnelChange &change) {
    if (isSameTunnel(tunnelOf(policy), shown))
        return prepareSwitch(policy, withTunnel(policy, change));
    // Another tunnel is left alone. WireGuard is as good as turned off if that one is off too.
    const bool allOff = std::ranges::none_of(policy.tunnels, &Tunnel::enabled);
    if (change.enabled == false && allOff)
        return {.kind = Kind::Unchanged};
    return refused(EditorProblem::SaveFailed);
}

PreparedChange prepareSplitDnsSwitch(const Policy &policy, bool on) {
    Policy changed = policy;
    changed.splitDns.enabled = on;
    if (on && splitDnsFault(changed.splitDns, policy.rules, policy.tunnels))
        return refused(EditorProblem::SplitDnsIncomplete);
    return prepareSwitch(policy, changed);
}

PreparedChange prepareTunnelDeletion(const Policy &policy, const Tunnel &confirmed) {
    if (policy.tunnels.isEmpty())
        return {.kind = Kind::Unchanged};
    if (!isSameTunnel(tunnelOf(policy), confirmed))
        return {.kind = Kind::Conflict};
    return {.kind = Kind::Change, .policy = policy};
}

PreparedChange prepareRuleDeletion(const Policy &policy, const LocalRule &rule,
                                   const RuleCopies &asked) {
    if (asked.alike > 1 && copiesOf(policy.rules, rule).alike < asked.alike)
        return {.kind = Kind::Unchanged};
    const auto changed = withoutRule(policy, rule, asked.withId > 1);
    // Of two with one id, none looks like the one that was shown. If only one is left, that is the other
    // one: this one is gone already.
    if (!changed && hasTwin(policy.rules, rule.id))
        return {.kind = Kind::Conflict};
    if (changed && movesSplitDns(policy, *changed, rule.id))
        return refused(EditorProblem::InvalidRule);
    return prepareSwitch(policy, changed.value_or(policy));
}

PreparedChange prepareRanges(const Policy &policy, const Tunnel &shown, const QStringList &ranges) {
    const auto tunnel = tunnelOf(policy);
    if (!tunnel)
        return refused(EditorProblem::SaveFailed);
    if (!isSameTunnel(tunnel, shown))
        return {.kind = Kind::Conflict};
    if (sameRanges(ranges, tunnel->routedRanges))
        return {.kind = Kind::Unchanged};
    if (!sameRanges(tunnel->routedRanges, shown.routedRanges))
        return {.kind = Kind::Conflict};
    if (const auto problem = rangesProblem(ranges, policy))
        return refused(*problem);
    return changeTo(withTunnel(policy, {.routedRanges = ranges}), policy);
}

PreparedChange prepareConditions(const Policy &policy, const Tunnel &shown,
                                 const ConditionsDraft &draft) {
    const auto conditions = conditionsFromDraft(draft);
    if (!conditions)
        return refused(conditionsProblem(draft).value_or(EditorProblem::SaveFailed));
    const auto tunnel = tunnelOf(policy);
    if (!tunnel)
        return refused(EditorProblem::SaveFailed);
    if (!isSameTunnel(tunnel, shown))
        return {.kind = Kind::Conflict};
    if (tunnel->conditions == *conditions)
        return {.kind = Kind::Unchanged};
    if (tunnel->conditions != shown.conditions)
        return {.kind = Kind::Conflict};
    return changeTo(withTunnel(policy, {.conditions = *conditions}), policy);
}

PreparedChange prepareRule(const Policy &policy, const std::optional<LocalRule> &original,
                           const RuleDraft &draft) {
    const auto rule = ruleFromDraft(draft);
    if (!rule)
        return refused(EditorProblem::InvalidRule);
    if (isStored(ruleOf(policy, rule->id), *rule))
        return {.kind = Kind::Unchanged};
    const auto changed = withRule(policy, original, *rule);
    return changed ? changeTo(*changed, policy) : PreparedChange{.kind = Kind::Conflict};
}

SplitDnsEdit openSplitDnsEdit(const Policy &policy, bool turnOn,
                              const std::optional<LocalRule> &stagedRule) {
    const bool isFresh = !hasSplitDnsSettings(policy);
    const SplitDnsDraft baseline = isFresh ? initialSplitDnsDraft(policy, dnsTunnelOf(policy))
                                           : splitDnsDraft(policy.splitDns);
    SplitDnsDraft draft = baseline;
    draft.enabled = draft.enabled || turnOn;
    if (stagedRule)
        draft = withLocalRule(
            withPath(draft, SplitDnsPath::Local, {}, policy.supportsSplitDnsPaths), stagedRule->id);
    return {.draft = draft, .baseline = baseline, .isFresh = isFresh, .stagedRule = stagedRule};
}

bool isChanged(const SplitDnsEdit &edit) {
    return edit.stagedRule || !sameSplitDnsDraft(edit.draft, edit.baseline);
}

std::optional<Policy> withStagedRule(const Policy &policy, const SplitDnsEdit &edit) {
    const auto &staged = edit.stagedRule;
    if (!staged || sameRule(ruleOf(policy, staged->id), staged))
        return policy;
    return withRule(policy, edit.replacedRule, *staged);
}

PreparedChange prepareSplitDns(const Policy &policy, const SplitDnsEdit &edit) {
    const auto candidate = withStagedRule(policy, edit);
    if (!candidate)
        return {.kind = Kind::Conflict};
    // Settings that are saved while turned off have to be complete as well.
    SplitDnsDraft turnedOn = edit.draft;
    turnedOn.enabled = true;
    const auto problem = splitDnsProblem(turnedOn, candidate->rules, dnsTunnelOf(*candidate));
    const auto changed = withSplitDns(*candidate, edit.draft, policy);
    if (!problem && changed == policy)
        return {.kind = Kind::Unchanged};
    const auto expected = edit.isFresh ? splitDnsDraft(SplitDns()) : edit.baseline;
    if (!sameSplitDnsMeaning(splitDnsDraft(policy.splitDns), expected))
        return {.kind = Kind::Conflict};
    if (problem || !changed)
        return refused(problem.value_or(EditorProblem::SplitDnsIncomplete));
    return {.kind = Kind::Change, .policy = *changed};
}

SplitDnsEdit rebased(SplitDnsEdit edit, const Policy &policy) {
    edit.baseline = splitDnsDraft(policy.splitDns);
    edit.isFresh = false;
    if (edit.stagedRule)
        edit.replacedRule = ruleOf(policy, edit.stagedRule->id);
    return edit;
}

} // namespace krtek::networks
