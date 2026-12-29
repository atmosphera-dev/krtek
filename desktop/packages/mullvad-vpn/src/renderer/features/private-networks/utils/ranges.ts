import {
  Cidr,
  formatCidr,
  networkContaining,
  parseAddress,
  parseNetwork,
  subtractCidrs,
} from '../../../../shared/private-networks/cidr';
import {
  ImportPreview,
  LocalNetworkAccess,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';
import { sameValue } from './same-value';

export type RangeProblem = 'range-invalid' | 'default-route' | 'range-duplicate' | 'range-is-local';

/** A range around the tunnel's own address, for a profile that only has default routes. */
export function suggestedRange(addresses: string[]): string | undefined {
  const parsed = addresses
    .map((address) => parseAddress(address.split('/')[0]))
    .filter((address) => address !== undefined);
  const address = parsed.find((address) => address.length === 4) ?? parsed[0];
  return address && formatCidr(networkContaining(address, address.length === 4 ? 24 : 64));
}

export function initialRanges(preview: ImportPreview): string[] {
  const suggestion = suggestedRange(preview.addresses);
  if (preview.routedPrefixes.length > 0) {
    return preview.routedPrefixes;
  }
  return suggestion === undefined ? [] : [suggestion];
}

/** Shown for information; they can never be routed. */
export function defaultRoutes(allowedIps: string[]): string[] {
  return allowedIps.filter((range) => {
    const parsed = parseNetwork(range);
    return parsed.type === 'cidr' && parsed.cidr.prefix === 0;
  });
}

/** What is wrong with one field, which is nothing while it is empty. */
export function rangeRowProblem(text: string): RangeProblem | undefined {
  if (text === '') {
    return undefined;
  }
  const parsed = parseNetwork(text);
  if (parsed.type !== 'cidr') {
    return 'range-invalid';
  }
  return parsed.cidr.prefix === 0 ? 'default-route' : undefined;
}

/** Ranges may contain each other, but the same range can't also be a local rule. */
export function rangesProblem(
  ranges: string[],
  policy: LocalNetworkAccess,
): RangeProblem | undefined {
  const local = new Set(policy.rules.flatMap((rule) => rule.cidrs).map(canonicalRange));
  const seen = new Set<string | undefined>();
  for (const range of ranges) {
    const problem = range === '' ? 'range-invalid' : rangeRowProblem(range);
    const canonical = canonicalRange(range);
    if (problem) {
      return problem;
    } else if (local.has(canonical)) {
      return 'range-is-local';
    } else if (seen.has(canonical)) {
      return 'range-duplicate';
    }
    seen.add(canonical);
  }
  return undefined;
}

/** Whether the daemon keeps the tunnel off, although it is on, until something is put right. */
export function isTunnelDamaged(tunnel: WireGuardTunnel, policy: LocalNetworkAccess): boolean {
  const { enabled, wifiNames, cidrs } = tunnel.conditions;
  // The daemon doesn't mind a range that is there twice, but what is behind it counts.
  const ranges = [...new Set(tunnel.routedPrefixes)];
  return (
    rangesProblem(ranges, policy) !== undefined ||
    cidrs.some((cidr) => canonicalRange(cidr) !== cidr) ||
    (enabled && wifiNames.length + cidrs.length === 0) ||
    new Set(wifiNames).size !== wifiNames.length ||
    new Set(cidrs).size !== cidrs.length
  );
}

/**
 * The parts of the ranges that the tunnel can't carry, because the peer's allowed IPs leave them
 * out. They are blocked all the same.
 */
export function rangesOutside(ranges: string[], allowedIps: string[]): string[] {
  const allowed = parseNetworks(allowedIps);
  return parseNetworks(ranges)
    .flatMap((range) => subtractCidrs(range, allowed))
    .map(formatCidr);
}

function parseNetworks(ranges: string[]): Cidr[] {
  return ranges.flatMap((range) => {
    const parsed = parseNetwork(range);
    return parsed.type === 'cidr' ? [parsed.cidr] : [];
  });
}

/** Whether these are the same ranges in the same order, however they are spelled. */
export function sameRanges(a: string[], b: string[]): boolean {
  const canonical = (ranges: string[]) => ranges.map((range) => canonicalRange(range) ?? range);
  return sameValue(canonical(a), canonical(b));
}

// The same range can be spelled in different ways in IPv6.
function canonicalRange(range: string): string | undefined {
  const parsed = parseNetwork(range);
  return parsed.type === 'cidr' ? formatCidr(parsed.cidr) : undefined;
}
