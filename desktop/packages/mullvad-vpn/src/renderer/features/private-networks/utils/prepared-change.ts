import {
  LocalNetworkAccess,
  LocalRule,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';
import { ConditionsDraft, conditionsProblem } from './conditions';
import {
  defaultSplitDns,
  hasSplitDnsSettings,
  hasTwin,
  isSameTunnel,
  policyProblem,
  sameRule,
  TunnelChange,
  tunnelOf,
  withoutRule,
  withRule,
  withTunnel,
} from './policy';
import { rangesProblem, sameRanges } from './ranges';
import { Row, rowTexts } from './rows';
import { RuleDraft, ruleFromDraft } from './rule-draft';
import { sameValue } from './same-value';
import {
  initialSplitDnsDraft,
  sameSplitDnsDraft,
  SplitDnsDraft,
  splitDnsDraftFrom,
  splitDnsProblem,
  withSplitDns,
} from './split-dns-draft';
import { splitDnsPolicyProblem } from './split-dns-policy';
import { EditorProblem } from './texts';

/**
 * What saving would do, decided against the current settings. `makeChange` prepares a change again
 * when the settings have moved on, so each function here changes one thing and keeps the rest.
 *
 * `unchanged` means that the settings are already as the user wanted. Nothing in here saves over a
 * change of the same thing that the user hasn't heard of: that is always a `conflict`.
 */
export type PreparedChange<P = EditorProblem> =
  | { type: 'change'; policy: LocalNetworkAccess }
  | { type: 'unchanged' }
  | { type: 'problem'; problem: P };

const conflict: PreparedChange = { type: 'problem', problem: 'conflict' };

function change(policy: LocalNetworkAccess, saved: LocalNetworkAccess): PreparedChange {
  return policyProblem(policy, saved) === undefined
    ? { type: 'change', policy }
    : { type: 'problem', problem: 'invalid-rule' };
}

export function prepareSwitch(
  policy: LocalNetworkAccess,
  update: (policy: LocalNetworkAccess) => LocalNetworkAccess,
): PreparedChange {
  const changed = update(policy);
  if (sameValue(changed, policy)) {
    return { type: 'unchanged' };
  }
  return change(changed, policy);
}

/** `shown` is the tunnel that the switch belonged to. */
export function prepareTunnelSwitch(
  policy: LocalNetworkAccess,
  shown: WireGuardTunnel,
  tunnelChange: TunnelChange,
): PreparedChange {
  if (isSameTunnel(tunnelOf(policy), shown)) {
    return prepareSwitch(policy, (policy) => withTunnel(policy, tunnelChange) ?? policy);
  }
  // Another tunnel is left alone. WireGuard is as good as turned off if that one is off too.
  return tunnelChange.enabled === false && policy.tunnels.every(({ enabled }) => !enabled)
    ? { type: 'unchanged' }
    : { type: 'problem', problem: 'save-failed' };
}

export function prepareSplitDnsSwitch(
  policy: LocalNetworkAccess,
  enabled: boolean,
): PreparedChange {
  const splitDns = { ...policy.splitDns, enabled };
  return enabled && splitDnsPolicyProblem(splitDns, policy.rules, policy.tunnels)
    ? { type: 'problem', problem: 'split-dns-incomplete' }
    : prepareSwitch(policy, (policy) => ({ ...policy, splitDns }));
}

/**
 * The user confirmed to delete this tunnel, whatever has been switched or edited in it since.
 * Another one in its place is a `conflict`, also after an import that kept the ID.
 */
export function prepareTunnelDeletion(
  policy: LocalNetworkAccess,
  confirmed: WireGuardTunnel,
): PreparedChange<'conflict'> {
  if (policy.tunnels.length === 0) {
    return { type: 'unchanged' };
  }
  return isSameTunnel(tunnelOf(policy), confirmed)
    ? { type: 'change', policy }
    : { type: 'problem', problem: 'conflict' };
}

/** `shown` is the tunnel the editor was opened for, or the one of the last conflict. */
export function prepareRanges(
  policy: LocalNetworkAccess,
  shown: WireGuardTunnel,
  rows: Row[],
): PreparedChange {
  const routedPrefixes = rowTexts(rows);
  const problem = rangesProblem(routedPrefixes, policy);
  const tunnel = tunnelOf(policy);
  if (tunnel === undefined) {
    return { type: 'problem', problem: 'save-failed' };
  } else if (!isSameTunnel(tunnel, shown)) {
    return conflict;
  } else if (sameRanges(routedPrefixes, tunnel.routedPrefixes)) {
    return { type: 'unchanged' };
  } else if (!sameRanges(tunnel.routedPrefixes, shown.routedPrefixes)) {
    return conflict;
  } else if (problem) {
    return { type: 'problem', problem };
  }
  return change(withTunnel(policy, { routedPrefixes }) ?? policy, policy);
}

/** `shown` are the settings the editor was opened with, or those of the last conflict. */
export function prepareConditions(
  policy: LocalNetworkAccess,
  shown: LocalNetworkAccess,
  draft: ConditionsDraft,
): PreparedChange {
  const problem = conditionsProblem(draft);
  const tunnel = tunnelOf(policy);
  const shownTunnel = tunnelOf(shown);
  if (problem) {
    return { type: 'problem', problem };
  } else if (tunnel === undefined) {
    return { type: 'problem', problem: 'save-failed' };
  } else if (!isSameTunnel(tunnel, shownTunnel)) {
    return conflict;
  } else if (sameValue(tunnel.conditions, draft.conditions)) {
    return { type: 'unchanged' };
  } else if (!sameValue(tunnel.conditions, shownTunnel?.conditions)) {
    return conflict;
  }
  return change(withTunnel(policy, { conditions: draft.conditions }) ?? policy, policy);
}

/**
 * `original` is the rule the editor was opened for, or the one of the last conflict. Undefined for
 * a new rule, and for one that was deleted since.
 */
export function prepareRule(
  policy: LocalNetworkAccess,
  original: LocalRule | undefined,
  draft: RuleDraft,
): PreparedChange {
  const rule = ruleFromDraft(draft);
  if (rule === undefined) {
    return { type: 'problem', problem: 'invalid-rule' };
  }
  if (
    sameRule(
      policy.rules.find((stored) => stored.id === rule.id),
      rule,
    )
  ) {
    return { type: 'unchanged' };
  }
  const changed = withRule(policy, original, rule);
  return changed ? change(changed, policy) : conflict;
}

/**
 * The user confirmed to delete this rule, whatever has been changed in it since. `hadTwin`: another
 * one had the same ID then.
 */
export function prepareRuleDeletion(
  policy: LocalNetworkAccess,
  rule: LocalRule,
  hadTwin = false,
): PreparedChange {
  const changed = withoutRule(policy, rule, hadTwin);
  // Of two with one ID, none looks like the one that was shown. If only one is left, that is the
  // other one: this one is gone already.
  if (!changed && hasTwin(policy.rules, rule)) {
    return conflict;
  }
  return prepareSwitch(policy, (policy) => changed ?? policy);
}

export interface SplitDnsEditorState {
  draft: SplitDnsDraft;
  /** What was stored when the editor opened, or when it last reported a conflict. */
  baseline: SplitDnsDraft;
  /** Nothing is stored yet, so saving also turns split DNS on. */
  fresh: boolean;
  /** A new rule to save together with the repair of split DNS settings that have no path. */
  stagedRule?: LocalRule;
  /** What was stored in place of that rule when the editor last reported a conflict. */
  replacedRule?: LocalRule;
}

/** `turnOn` is for the switch that found the stored settings incomplete. */
export function openSplitDnsEditor(
  policy: LocalNetworkAccess,
  { turnOn = false, stagedRule }: { turnOn?: boolean; stagedRule?: LocalRule } = {},
): SplitDnsEditorState {
  const fresh = !hasSplitDnsSettings(policy);
  const baseline = fresh ? initialSplitDnsDraft(policy) : splitDnsDraftFrom(policy.splitDns);
  const draft: SplitDnsDraft = {
    ...baseline,
    enabled: baseline.enabled || turnOn,
    ...(stagedRule && {
      path: 'local',
      explicitPath: policy.supportsSplitDnsPaths,
      localRuleId: stagedRule.id,
      explicitLocalRule: true,
      tunnelId: undefined,
      strayTunnel: false,
    }),
  };
  return { draft, baseline, fresh, stagedRule };
}

export function isSplitDnsEditorDirty(state: SplitDnsEditorState): boolean {
  return state.stagedRule !== undefined || !sameSplitDnsDraft(state.draft, state.baseline);
}

/** The settings that the editor offers rules and tunnels from. Undefined is a conflict. */
export function withStagedRule(
  policy: LocalNetworkAccess,
  { stagedRule, replacedRule }: SplitDnsEditorState,
): LocalNetworkAccess | undefined {
  const stored = stagedRule && policy.rules.find((rule) => rule.id === stagedRule.id);
  return stagedRule && !sameRule(stored, stagedRule)
    ? withRule(policy, replacedRule, stagedRule)
    : policy;
}

export function prepareSplitDns(
  policy: LocalNetworkAccess,
  state: SplitDnsEditorState,
): PreparedChange {
  const candidate = withStagedRule(policy, state);
  if (candidate === undefined) {
    return conflict;
  }
  // Settings that are saved while turned off have to be complete as well.
  const problem = splitDnsProblem(
    { ...state.draft, enabled: true },
    candidate.rules,
    tunnelOf(candidate),
  );
  const changed = withSplitDns(candidate, state.draft, policy);
  if (!problem && sameValue(changed, policy)) {
    return { type: 'unchanged' };
  }
  const stored = splitDnsDraftFrom(policy.splitDns);
  const expected = state.fresh ? splitDnsDraftFrom(defaultSplitDns) : state.baseline;
  if (!sameSplitDnsDraft(stored, expected)) {
    return conflict;
  }
  return problem || !changed
    ? { type: 'problem', problem: problem ?? 'split-dns-incomplete' }
    : { type: 'change', policy: changed };
}

/** After a conflict the user has seen the message, so a second save may replace what is stored. */
export function rebaseSplitDnsEditor(
  policy: LocalNetworkAccess,
  state: SplitDnsEditorState,
): SplitDnsEditorState {
  return {
    ...state,
    baseline: splitDnsDraftFrom(policy.splitDns),
    fresh: false,
    replacedRule: policy.rules.find((rule) => rule.id === state.stagedRule?.id),
  };
}
