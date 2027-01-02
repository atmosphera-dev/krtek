// Numeric addresses and ranges, with the same rules as Android's LocalCidr.
// Nothing in here looks up names.

export interface Cidr {
  address: number[];
  prefix: number;
}

export type CidrError =
  | { type: 'malformed' }
  | { type: 'noncanonical'; suggested: string }
  | { type: 'outside-local-scope' };

export type CidrResult = { type: 'cidr'; cidr: Cidr } | CidrError;

const LOCAL_SCOPES: Cidr[] = [
  ['10.0.0.0', 8],
  ['172.16.0.0', 12],
  ['192.168.0.0', 16],
  ['169.254.0.0', 16],
  ['fc00::', 7],
  ['fe80::', 10],
].map(([address, prefix]) => ({
  address: parseAddress(address as string)!,
  prefix: prefix as number,
}));

export function parseAddress(text: string): number[] | undefined {
  return text.includes(':') ? parseIpv6(text) : parseIpv4(text);
}

function parseIpv4(text: string): number[] | undefined {
  const parts = text.split('.');
  const valid =
    parts.length === 4 &&
    parts.every((part) => /^(0|[1-9][0-9]{0,2})$/.test(part) && Number(part) <= 255);
  return valid ? parts.map(Number) : undefined;
}

function parseIpv6(text: string): number[] | undefined {
  const halves = text.split('::');
  if (halves.length > 2) {
    return undefined;
  }
  const compressed = halves.length === 2;
  // An embedded IPv4 address is only allowed at the very end.
  const left = parseWords(halves[0], !compressed);
  const right = compressed ? parseWords(halves[1], true) : [];
  if (left === undefined || right === undefined) {
    return undefined;
  }
  const missing = 8 - left.length - right.length;
  if (compressed ? missing < 1 : missing !== 0) {
    return undefined;
  }
  const words = [...left, ...new Array<number>(missing).fill(0), ...right];
  return words.flatMap((word) => [word >> 8, word & 255]);
}

function parseWords(text: string, allowIpv4: boolean): number[] | undefined {
  const groups = text === '' ? [] : text.split(':');
  const words: number[] = [];
  for (const [index, group] of groups.entries()) {
    if (group.includes('.')) {
      const ipv4 = allowIpv4 && index === groups.length - 1 ? parseIpv4(group) : undefined;
      if (ipv4 === undefined) {
        return undefined;
      }
      words.push((ipv4[0] << 8) | ipv4[1], (ipv4[2] << 8) | ipv4[3]);
    } else if (/^[0-9a-fA-F]{1,4}$/.test(group)) {
      words.push(parseInt(group, 16));
    } else {
      return undefined;
    }
  }
  return words;
}

export function formatAddress(address: number[]): string {
  if (address.length === 4) {
    return address.join('.');
  }
  const words = Array.from({ length: 8 }, (_, i) => (address[2 * i] << 8) | address[2 * i + 1]);
  const zeros = longestZeroRun(words);
  const hex = (part: number[]) => part.map((word) => word.toString(16)).join(':');
  return zeros === undefined
    ? hex(words)
    : `${hex(words.slice(0, zeros.start))}::${hex(words.slice(zeros.start + zeros.length))}`;
}

// A single zero group is written out, as in RFC 5952.
function longestZeroRun(words: number[]): { start: number; length: number } | undefined {
  let best: { start: number; length: number } | undefined;
  let start = 0;
  for (let end = 0; end <= words.length; end++) {
    if (end === words.length || words[end] !== 0) {
      const length = end - start;
      if (length > (best?.length ?? 1)) {
        best = { start, length };
      }
      start = end + 1;
    }
  }
  return best;
}

export function formatCidr(cidr: Cidr): string {
  return `${formatAddress(cidr.address)}/${cidr.prefix}`;
}

export function networkContaining(address: number[], prefix: number): Cidr {
  return {
    prefix,
    address: address.map((byte, index) => {
      const bits = Math.min(Math.max(prefix - index * 8, 0), 8);
      return byte & (0xff << (8 - bits)) & 0xff;
    }),
  };
}

export function sameAddress(a: number[], b: number[]): boolean {
  return a.length === b.length && a.every((byte, index) => byte === b[index]);
}

export function cidrContains(cidr: Cidr, address: number[]): boolean {
  return (
    cidr.address.length === address.length &&
    sameAddress(networkContaining(address, cidr.prefix).address, cidr.address)
  );
}

export function cidrCovers(outer: Cidr, inner: Cidr): boolean {
  return outer.prefix <= inner.prefix && cidrContains(outer, inner.address);
}

/** What is left of a network without the others, in as few networks as possible. */
export function subtractCidrs(cidr: Cidr, others: Cidr[]): Cidr[] {
  if (others.some((other) => cidrCovers(other, cidr))) {
    return [];
  }
  const inside = others.filter((other) => cidrCovers(cidr, other));
  return inside.length === 0
    ? [cidr]
    : halvesOf(cidr).flatMap((half) => subtractCidrs(half, inside));
}

function halvesOf({ address, prefix }: Cidr): Cidr[] {
  const nextBit = 0x80 >> prefix % 8;
  const position = Math.floor(prefix / 8);
  const upper = address.map((byte, index) => (index === position ? byte | nextBit : byte));
  return [address, upper].map((address) => ({ address, prefix: prefix + 1 }));
}

/** An address with a prefix length. Host bits are kept. */
export function parsePrefix(text: string): Cidr | undefined {
  const [addressText, prefixText, ...rest] = text.split('/');
  const address = parseAddress(addressText);
  if (address === undefined || rest.length > 0 || !/^[0-9]+$/.test(prefixText ?? '')) {
    return undefined;
  }
  const prefix = Number(prefixText);
  return prefix <= address.length * 8 ? { address, prefix } : undefined;
}

/** A network without host bits. */
export function parseNetwork(text: string): CidrResult {
  const parsed = parsePrefix(text);
  if (parsed === undefined) {
    return { type: 'malformed' };
  }
  const cidr = networkContaining(parsed.address, parsed.prefix);
  return sameAddress(cidr.address, parsed.address)
    ? { type: 'cidr', cidr }
    : { type: 'noncanonical', suggested: formatCidr(cidr) };
}

/** A network that lies completely in one private or link-local range. */
export function parseLocalCidr(text: string): CidrResult {
  const result = parseNetwork(text);
  if (result.type !== 'cidr') {
    return result;
  }
  const { cidr } = result;
  const isLocal = LOCAL_SCOPES.some(
    (scope) => cidr.prefix >= scope.prefix && cidrContains(scope, cidr.address),
  );
  return isLocal ? result : { type: 'outside-local-scope' };
}

/** Accepts host bits and returns the network, for auto-switch conditions. */
export function normalizeIpv4Cidr(input: string): string | undefined {
  const parsed = parsePrefix(input.trim());
  return parsed?.address.length === 4
    ? formatCidr(networkContaining(parsed.address, parsed.prefix))
    : undefined;
}

/** The one spelling of a numeric address, or undefined for anything else. */
export function normalizeAddress(text: string): string | undefined {
  const address = parseAddress(text);
  return address && formatAddress(address);
}
