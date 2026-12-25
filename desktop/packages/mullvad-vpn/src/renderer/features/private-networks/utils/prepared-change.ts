import {
  LocalNetworkAccess,
  LocalRule,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';
import { ConditionsDraft, conditionsProblem } from './conditions';
import {
  defaultSplitDns,
  hasSplitDnsSettings,
  policyProblem,
  TunnelChange,
  tunnelOf,
  withoutRule,
  withRule,
  withTunnel,
} from './policy';
import { rangesProblem } from './ranges';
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
import { EditorProblem } from './texts';

/**
 * What saving would do, decided against the current settings. Nothing in here saves over a change
 * that the user hasn't seen: that is always a `conflict`, and the user decides what happens next.
 */
export type PreparedChange =
  | { type: 'change'; policy: LocalNetworkAccess }
  | { type: 'unchanged' }
  | { type: 'problem'; problem: EditorProblem };

const conflict: PreparedChange = { type: 'problem', problem: 'conflict' };

function change(policy: LocalNetworkAccess): PreparedChange {
  return policyProblem(policy) === undefined
    ? { type: 'change', policy }
    : { type: 'problem', problem: 'invalid-rule' };
}

/** A switch never changes settings that are invalid; only an editor may repair those. */
export function prepareSwitch(
  policy: LocalNetworkAccess,
  update: (policy: LocalNetworkAccess) => LocalNetworkAccess | undefined,
): PreparedChange {
  const changed = policyProblem(policy) === undefined ? update(policy) : undefined;
  return changed ? change(changed) : { type: 'unchanged' };
}

export function prepareTunnelSwitch(
  policy: LocalNetworkAccess,
  tunnelChange: TunnelChange,
): PreparedChange {
  return prepareSwitch(policy, (policy) => withTunnel(policy, tunnelChange));
}

/** `shown` is the tunnel the editor was opened for. Other settings may have changed since. */
export function prepareRanges(
  policy: LocalNetworkAccess,
  shown: WireGuardTunnel,
  rows: Row[],
): PreparedChange {
  const routedPrefixes = rowTexts(rows);
  const problem = rangesProblem(routedPrefixes, policy);
  if (!sameValue(tunnelOf(policy), shown)) {
    return conflict;
  } else if (sameValue(routedPrefixes, shown.routedPrefixes)) {
    return { type: 'unchanged' };
  } else if (problem) {
    return { type: 'problem', problem };
  }
  return change(withTunnel(policy, { routedPrefixes }) ?? policy);
}

/** `shown` are the settings the editor was opened with. */
export function prepareConditions(
  policy: LocalNetworkAccess,
  shown: LocalNetworkAccess,
  draft: ConditionsDraft,
): PreparedChange {
  const problem = conditionsProblem(draft);
  if (problem) {
    return { type: 'problem', problem };
  } else if (policy.snapshot !== shown.snapshot) {
    return conflict;
  }
  const changed = withTunnel(policy, { conditions: draft.conditions });
  return changed ? change(changed) : { type: 'unchanged' };
}

/** `original` is the rule the editor was opened for, or undefined for a new one. */
export function prepareRule(
  policy: LocalNetworkAccess,
  original: LocalRule | undefined,
  draft: RuleDraft,
): PreparedChange {
  const rule = ruleFromDraft(draft);
  if (rule === undefined) {
    return { type: 'problem', problem: 'invalid-rule' };
  }
  const changed = withRule(policy, original, rule);
  if (changed === undefined) {
    return conflict;
  }
  return sameValue(rule, original) ? { type: 'unchanged' } : change(changed);
}

export function prepareRuleDeletion(
  policy: LocalNetworkAccess,
  original: LocalRule,
): PreparedChange {
  const changed = withoutRule(policy, original);
  if (changed === undefined) {
    return conflict;
  }
  // Not "unchanged" as for a switch: the user confirmed this and has to hear that it failed.
  return policyProblem(policy) === undefined
    ? change(changed)
    : { type: 'problem', problem: 'invalid-rule' };
}

export interface SplitDnsEditorState {
  draft: SplitDnsDraft;
  /** What was stored when the editor opened, or when it last reported a conflict. */
  baseline: SplitDnsDraft;
  /** Nothing is stored yet, so saving also turns split DNS on. */
  fresh: boolean;
  /** A new rule to save together with the repair of split DNS settings that have no path. */
  stagedRule?: LocalRule;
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
  { stagedRule }: SplitDnsEditorState,
): LocalNetworkAccess | undefined {
  return stagedRule ? withRule(policy, undefined, stagedRule) : policy;
}

export function prepareSplitDns(
  policy: LocalNetworkAccess,
  state: SplitDnsEditorState,
): PreparedChange {
  const candidate = withStagedRule(policy, state);
  const stored = splitDnsDraftFrom(policy.splitDns);
  const expected = state.fresh ? splitDnsDraftFrom(defaultSplitDns) : state.baseline;
  if (candidate === undefined || !sameSplitDnsDraft(stored, expected)) {
    return conflict;
  }
  // Settings that are saved while turned off have to be complete as well.
  const problem = splitDnsProblem(
    { ...state.draft, enabled: true },
    candidate.rules,
    tunnelOf(candidate),
  );
  const changed = withSplitDns(candidate, state.draft);
  return problem || !changed
    ? { type: 'problem', problem: problem ?? 'split-dns-incomplete' }
    : { type: 'change', policy: changed };
}

/** After a conflict the user has seen the message, so a second save may replace what is stored. */
export function rebaseSplitDnsEditor(
  policy: LocalNetworkAccess,
  state: SplitDnsEditorState,
): SplitDnsEditorState {
  return { ...state, baseline: splitDnsDraftFrom(policy.splitDns), fresh: false };
}
