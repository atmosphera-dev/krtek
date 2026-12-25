import {
  cidrContains,
  normalizeAddress,
  parseAddress,
  parseNetwork,
  sameAddress,
} from '../../../../shared/private-networks/cidr';
import {
  LocalRule,
  SplitDnsPath,
  SplitDnsPolicy,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';

/** The parts of a saved or previewed tunnel that decide whether it can reach a DNS server. */
export type SplitDnsTunnel = Pick<
  WireGuardTunnel,
  'id' | 'enabled' | 'dnsServers' | 'addresses' | 'peerAllowedIps'
>;

export function usesLocal(path: SplitDnsPath): boolean {
  return path !== 'tunnel';
}

export function usesTunnel(path: SplitDnsPath): boolean {
  return path !== 'local';
}

const LABEL = /^(xn--[a-z0-9-]*[a-z0-9]|(?!..--)[a-z0-9]([a-z0-9-]*[a-z0-9])?)$/;

/**
 * The one spelling of a domain, in ASCII and with the final dot, or undefined if it isn't one. The
 * daemon has the last word when saving; test/fixtures/split_dns_names.json keeps them the same.
 */
export function normalizeDomain(input: string): string | undefined {
  const text = input.trim().replace(/^\./, '').replace(/\.$/, '');
  // Everything else in ASCII means something to a URL, which does the Unicode conversion below.
  if (text === '' || parseAddress(text) || /[^a-z0-9.\u0080-\u{10ffff}-]/iu.test(text)) {
    return undefined;
  }
  const domain = toAscii(text);
  if (domain === undefined || domain.length > 253 || parseAddress(domain)) {
    return undefined;
  }
  const labels = domain.split('.');
  return labels.every((label) => label.length <= 63 && LABEL.test(label))
    ? `${domain}.`
    : undefined;
}

function toAscii(text: string): string | undefined {
  try {
    return new URL(`http://${text}`).hostname;
  } catch {
    return undefined;
  }
}

/** Without the final dot. A stored value that isn't valid is shown as it is, to be repaired. */
export function domainText(domain: string): string {
  return normalizeDomain(domain) === domain ? domain.replace(/\.$/, '') : domain;
}

/** The peer has to accept the server's address, whatever is routed for apps. */
export function canReachThrough(tunnel: SplitDnsTunnel, resolver: string): boolean {
  const address = parseAddress(resolver);
  if (address === undefined || !isUnicastHost(address)) {
    return false;
  }
  const assigned = tunnel.addresses
    .map((assigned) => parseAddress(assigned.split('/')[0]))
    .filter((assigned) => assigned !== undefined);
  return (
    assigned.some((assigned) => assigned.length === address.length) &&
    !assigned.some((assigned) => sameAddress(assigned, address)) &&
    tunnel.peerAllowedIps.some((range) => {
      const parsed = parseNetwork(range);
      return parsed.type === 'cidr' && cidrContains(parsed.cidr, address);
    })
  );
}

function isUnicastHost(address: number[]): boolean {
  const isIpv4 = address.length === 4;
  const isUnspecified = address.every((byte) => byte === 0);
  const isLoopback = isIpv4
    ? address[0] === 127
    : address.slice(0, -1).every((byte) => byte === 0) && address[15] === 1;
  const isMulticast = isIpv4 ? address[0] >= 224 && address[0] < 240 : address[0] === 0xff;
  const isBroadcast = isIpv4 && address.every((byte) => byte === 255);
  return !isUnspecified && !isLoopback && !isMulticast && !isBroadcast;
}

export function ruleCovers(rule: LocalRule, resolver: string): boolean {
  const address = parseAddress(resolver);
  return rule.cidrs.some((cidr) => {
    const parsed = parseNetwork(cidr);
    return address !== undefined && parsed.type === 'cidr' && cidrContains(parsed.cidr, address);
  });
}

/** Undefined when the settings point to a path that they don't use. */
export function effectivePath(splitDns: SplitDnsPolicy): SplitDnsPath | undefined {
  const path = splitDns.path ?? (splitDns.tunnel === undefined ? 'local' : 'tunnel');
  const conflicts =
    (!usesLocal(path) && splitDns.localRuleId !== undefined) ||
    (!usesTunnel(path) && splitDns.tunnel !== undefined);
  return conflicts ? undefined : path;
}

export type SplitDnsPolicyProblem =
  | 'invalid-domain'
  | 'missing-domain'
  | 'missing-resolver'
  | 'missing-association'
  | 'unknown-association'
  | 'conflicting-paths'
  | 'resolver-not-covered'
  | 'tunnel-cannot-reach-resolver';

export function splitDnsPolicyProblem(
  splitDns: SplitDnsPolicy,
  rules: LocalRule[],
  tunnels: SplitDnsTunnel[],
): SplitDnsPolicyProblem | undefined {
  const path = effectivePath(splitDns);
  const resolver = splitDns.resolver && normalizeAddress(splitDns.resolver);
  if (splitDns.suffixes.some((suffix) => normalizeDomain(suffix) === undefined)) {
    return 'invalid-domain';
  } else if (path === undefined) {
    return 'conflicting-paths';
  } else if (!splitDns.enabled) {
    return undefined;
  } else if (splitDns.suffixes.length === 0) {
    return 'missing-domain';
  } else if (!resolver) {
    return 'missing-resolver';
  }
  return (
    (usesLocal(path) ? localPathProblem(splitDns.localRuleId, rules, resolver) : undefined) ??
    (usesTunnel(path) ? tunnelPathProblem(splitDns.tunnel?.id, tunnels, resolver) : undefined)
  );
}

// Whether the rule or tunnel is turned on doesn't matter; saving never turns one on.
function localPathProblem(
  id: string | undefined,
  rules: LocalRule[],
  resolver: string,
): SplitDnsPolicyProblem | undefined {
  const rule = rules.find((rule) => rule.id === id);
  if (id === undefined) {
    return 'missing-association';
  } else if (rule === undefined) {
    return 'unknown-association';
  }
  return ruleCovers(rule, resolver) ? undefined : 'resolver-not-covered';
}

function tunnelPathProblem(
  id: string | undefined,
  tunnels: SplitDnsTunnel[],
  resolver: string,
): SplitDnsPolicyProblem | undefined {
  const tunnel = tunnels.find((tunnel) => tunnel.id === id);
  if (id === undefined) {
    return 'missing-association';
  } else if (tunnel === undefined) {
    return 'unknown-association';
  }
  return canReachThrough(tunnel, resolver) ? undefined : 'tunnel-cannot-reach-resolver';
}
