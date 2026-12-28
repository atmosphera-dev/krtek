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

export function policyProblem(policy: LocalNetworkAccess): PolicyProblem | undefined {
  const { rules, tunnels } = policy;
  if (tunnels.length > maxTunnels) {
    return 'too-many-tunnels';
  } else if (rules.length > maxRules) {
    return 'too-many-rules';
  } else if (new Set(rules.map((rule) => rule.id)).size !== rules.length) {
    return 'duplicate-rule';
  }
  return (
    rules.map(ruleProblem).find((problem) => problem !== undefined) ??
    (splitDnsPolicyProblem(policy.splitDns, rules, tunnels) ? 'invalid-split-dns' : undefined)
  );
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
 * - `invalid`: readable, but the daemon would refuse any change.
 * - `split-dns-invalid`: only split DNS is wrong, and its editor can repair it.
 */
export type PolicyCondition = 'loading' | 'unreadable' | 'invalid' | 'split-dns-invalid' | 'ready';

export function policyCondition(reading?: LocalNetworkAccessReading): PolicyCondition {
  if (reading === undefined) {
    return 'loading';
  } else if (reading === 'unreadable') {
    return 'unreadable';
  } else if (policyProblem(reading) === undefined) {
    return 'ready';
  }
  return hasRepairableSplitDns(reading) ? 'split-dns-invalid' : 'invalid';
}

export function hasRepairableSplitDns(policy: LocalNetworkAccess): boolean {
  return (
    policyProblem(policy) !== undefined &&
    policyProblem({ ...policy, splitDns: defaultSplitDns }) === undefined
  );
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
 * shown (`original`), or that a new rule's ID is taken.
 */
export function withRule(
  policy: LocalNetworkAccess,
  original: LocalRule | undefined,
  rule: LocalRule,
): LocalNetworkAccess | undefined {
  const stored = policy.rules.find((stored) => stored.id === rule.id);
  if (!sameValue(stored, original)) {
    return undefined;
  }
  return {
    ...policy,
    rules:
      original === undefined
        ? [...policy.rules, rule]
        : policy.rules.map((stored) => (stored.id === rule.id ? rule : stored)),
  };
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

/** Undefined when there is no such rule. */
export function withoutRule(
  policy: LocalNetworkAccess,
  id: string,
): LocalNetworkAccess | undefined {
  return policy.rules.some((rule) => rule.id === id)
    ? { ...policy, rules: policy.rules.filter((rule) => rule.id !== id) }
    : undefined;
}
