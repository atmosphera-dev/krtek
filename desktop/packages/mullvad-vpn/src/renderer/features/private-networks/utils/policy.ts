import {
  BlockedDnsReason,
  LocalNetworkAccess,
  LocalNetworkAccessReading,
  LocalRule,
  SplitDnsPolicy,
  SplitDnsState,
  WireGuardState,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';
import { sameValue } from './same-value';
import { splitDnsPolicyProblem } from './split-dns-policy';

export const maxTunnels = 1;
export const maxRules = 64;
export const maxRuleNameLength = 64;
export const maxRangesPerRule = 32;
export const maxWifiNamesPerRule = 16;

export const defaultSplitDns: SplitDnsPolicy = { enabled: false, suffixes: [] };

export type PolicyProblem =
  | 'too-many-tunnels'
  | 'too-many-rules'
  | 'duplicate-rule'
  | 'name-too-long'
  | 'too-many-ranges'
  | 'too-many-wifi-names'
  | 'enabled-rule-without-ranges'
  | 'invalid-split-dns';

/**
 * What the daemon would refuse. Whatever is damaged in `saved` already, and is the same in `policy`
 * or only off now, is no problem: one damaged entry must not lock the rest.
 */
export function policyProblem(
  policy: LocalNetworkAccess,
  saved?: LocalNetworkAccess,
): PolicyProblem | undefined {
  const { rules, tunnels, splitDns } = policy;
  if (tunnels.length > Math.max(maxTunnels, saved?.tunnels.length ?? 0)) {
    return 'too-many-tunnels';
  }
  const damaged = (saved?.rules ?? []).filter((_, index) => storedRuleProblem(saved!.rules, index));
  for (const [index, rule] of rules.entries()) {
    const problem = storedRuleProblem(rules, index);
    const old = damaged.findIndex(
      (old) => sameValue(old, rule) || sameValue({ ...old, enabled: false }, rule),
    );
    if (problem && old < 0) {
      return problem;
    } else if (problem) {
      // Each excuses only one.
      damaged.splice(old, 1);
    }
  }
  const keepsSplitDns =
    saved !== undefined &&
    isSplitDnsDamaged(saved) &&
    (sameValue(saved.splitDns, splitDns) ||
      sameValue({ ...saved.splitDns, enabled: false }, splitDns));
  return isSplitDnsDamaged(policy) && !keepsSplitDns ? 'invalid-split-dns' : undefined;
}

export function isSplitDnsDamaged({ splitDns, rules, tunnels }: LocalNetworkAccess): boolean {
  return splitDnsPolicyProblem(splitDns, rules, tunnels) !== undefined;
}

/** What is wrong with a saved rule. The daemon keeps it off, and blocks its ranges if it is on. */
export function storedRuleProblem(rules: LocalRule[], index: number): PolicyProblem | undefined {
  const rule = rules[index];
  if (index >= maxRules) {
    return 'too-many-rules';
  } else if (rules.findIndex(({ id }) => id === rule.id) < index) {
    return 'duplicate-rule';
  }
  return ruleProblem(rule);
}

/** Tells rules apart that have the same ID, which only a damaged file can have. */
export function ruleKey(rules: LocalRule[], index: number): string {
  const { id } = rules[index];
  const before = rules.slice(0, index).filter((rule) => rule.id === id).length;
  return before === 0 ? id : `${id}.${before}`;
}

export function ruleWithKey(rules: LocalRule[], key: string): LocalRule | undefined {
  return rules.find((_, index) => ruleKey(rules, index) === key);
}

export function ruleProblem(rule: LocalRule): PolicyProblem | undefined {
  // Counts characters like the daemon does, so an emoji is one.
  if ([...rule.name].length > maxRuleNameLength) {
    return 'name-too-long';
  } else if (rule.cidrs.length > maxRangesPerRule) {
    return 'too-many-ranges';
  } else if (rule.wifiNames.length > maxWifiNamesPerRule) {
    return 'too-many-wifi-names';
  }
  return rule.enabled && rule.cidrs.length === 0 ? 'enabled-rule-without-ranges' : undefined;
}

/**
 * - `loading`: nothing was read from the daemon yet.
 * - `unreadable`: stored settings that this app doesn't understand. Nothing may be changed.
 * - `split-dns-invalid`: split DNS is wrong, and its editor can repair it. The rest works.
 */
export type PolicyCondition = 'loading' | 'unreadable' | 'split-dns-invalid' | 'ready';

export function policyCondition(reading?: LocalNetworkAccessReading): PolicyCondition {
  if (reading === undefined) {
    return 'loading';
  } else if (reading === 'unreadable') {
    return 'unreadable';
  }
  return isSplitDnsDamaged(reading) ? 'split-dns-invalid' : 'ready';
}

/** Whether everything except split DNS can be changed. */
export function canChangePolicy(condition: PolicyCondition): boolean {
  return condition === 'ready' || condition === 'split-dns-invalid';
}

/** As on Android, a tunnel that has to be imported again can be turned off, but not on. */
export function canSwitchTunnel(
  tunnel: Pick<WireGuardTunnel, 'enabled'>,
  state?: WireGuardState,
): boolean {
  return tunnel.enabled || state?.type !== 'keys-unavailable';
}

/** Whether split DNS is not what the user has set up. Its page says why. */
export function splitDnsNeedsAttention(
  condition: PolicyCondition,
  state?: SplitDnsState,
  blocked: BlockedDnsReason[] = [],
): boolean {
  return (
    blocked.length > 0 ||
    condition === 'unreadable' ||
    condition === 'split-dns-invalid' ||
    state === 'port-in-use' ||
    state === 'failed'
  );
}

export function hasSplitDnsSettings(policy: LocalNetworkAccess): boolean {
  return !sameValue(policy.splitDns, defaultSplitDns);
}

/** Split DNS can only be set up with something to send the questions through. */
export function hasSplitDnsConnection(policy: LocalNetworkAccess): boolean {
  return policy.rules.length > 0 || policy.tunnels.length > 0;
}

/** Today there is one tunnel. More than one is not something this app can show. */
export function tunnelOf(policy: LocalNetworkAccess): WireGuardTunnel | undefined {
  return policy.tunnels.length === 1 ? policy.tunnels[0] : undefined;
}

/** Not when it was imported again: that can be another server, and has other keys. */
export function isSameTunnel(a?: WireGuardTunnel, b?: WireGuardTunnel): boolean {
  return a !== undefined && a.id === b?.id && a.importId === b.importId;
}

export type TunnelChange = Partial<
  Pick<WireGuardTunnel, 'enabled' | 'routeThroughMullvad' | 'routedPrefixes' | 'conditions'>
>;

/** Undefined when there is nothing to change. */
export function withTunnel(
  policy: LocalNetworkAccess,
  change: TunnelChange,
): LocalNetworkAccess | undefined {
  const tunnel = tunnelOf(policy);
  const changed = tunnel && { ...tunnel, ...change };
  return changed && !sameValue(changed, tunnel) ? { ...policy, tunnels: [changed] } : undefined;
}

/**
 * Adds or replaces a rule. Undefined means that the stored rule is no longer the one the user was
 * shown (`original`), or that a new rule's ID is taken. One that has the ID of another gets its own.
 */
export function withRule(
  policy: LocalNetworkAccess,
  original: LocalRule | undefined,
  rule: LocalRule,
): LocalNetworkAccess | undefined {
  const { rules } = policy;
  if (original === undefined) {
    const isTaken = rules.some((stored) => stored.id === rule.id);
    return isTaken ? undefined : { ...policy, rules: [...rules, rule] };
  }
  const index = rules.map((stored) => sameValue(stored, original)).lastIndexOf(true);
  if (index < 0 || original.id !== rule.id) {
    return undefined;
  }
  const isDuplicate = storedRuleProblem(rules, index) === 'duplicate-rule';
  const edited = isDuplicate ? { ...rule, id: crypto.randomUUID() } : rule;
  return { ...policy, rules: rules.map((stored, i) => (i === index ? edited : stored)) };
}

/** The daemon stores a range or a Wi-Fi name that a rule has twice only once. */
export function sameRule(a: LocalRule | undefined, b: LocalRule | undefined): boolean {
  const content = (rule?: LocalRule) =>
    rule && {
      ...rule,
      cidrs: [...new Set(rule.cidrs)],
      wifiNames: [...new Set(rule.wifiNames)],
    };
  return sameValue(content(a), content(b));
}

/**
 * Undefined when there is no such rule. If a damaged file has two with the same ID, only the one that
 * looks like `rule` goes.
 */
export function withoutRule(
  policy: LocalNetworkAccess,
  rule: LocalRule,
): LocalNetworkAccess | undefined {
  const withId = policy.rules.filter(({ id }) => id === rule.id);
  const shown = withId.length > 1 ? withId.filter((stored) => sameRule(stored, rule)) : withId;
  const gone = shown.at(-1);
  return gone && { ...policy, rules: policy.rules.filter((stored) => stored !== gone) };
}
