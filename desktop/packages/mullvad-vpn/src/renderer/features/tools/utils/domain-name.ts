import { normalizeDomain } from '../../private-networks/utils/split-dns-policy';

/** A complete name to look up. Unlike in split DNS, a name can't start with a dot. */
export function normalizeDomainName(input: string): string | undefined {
  return input.trim().startsWith('.') ? undefined : normalizeDomain(input)?.replace(/\.$/, '');
}
