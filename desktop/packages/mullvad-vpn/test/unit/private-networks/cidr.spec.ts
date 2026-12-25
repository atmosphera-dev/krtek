import { describe, expect, it } from 'vitest';

import {
  cidrContains,
  formatCidr,
  normalizeAddress,
  normalizeIpv4Cidr,
  parseAddress,
  parseLocalCidr,
  parseNetwork,
  parsePrefix,
} from '../../../src/shared/private-networks/cidr';

// The same cases as Android's LocalNetworkAccessTest, HomeConditionsDraftTest and
// SplitDnsPolicyTest.
describe('IP ranges', () => {
  it('should accept only ranges that are completely local', () => {
    for (const text of [
      '10.0.0.0/8',
      '172.16.0.0/12',
      '192.168.0.0/16',
      '169.254.0.0/16',
      'fc00::/7',
      'fe80::/10',
      '192.168.240.10/32',
      'fd42::10/124',
      'fe80::10/128',
    ]) {
      const parsed = parseLocalCidr(text);
      expect(parsed.type === 'cidr' && formatCidr(parsed.cidr), text).toBe(text);
    }
    for (const text of [
      '0.0.0.0/0',
      '10.0.0.0/7',
      '100.64.0.0/10',
      '203.0.113.0/24',
      '127.0.0.1/32',
      '224.0.0.0/4',
      '255.255.255.255/32',
      '::/0',
      '::1/128',
      '2001:db8::/32',
      'ff02::/16',
      '::ffff:10.0.0.1/128',
    ]) {
      expect(parseLocalCidr(text), text).toEqual({ type: 'outside-local-scope' });
    }
  });

  it('should reject everything that is not an address with a prefix length', () => {
    for (const text of [
      'localhost/32',
      '10.0.0.1',
      ' 10.0.0.0/8',
      '10.0.0.0/+8',
      '010.0.0.0/8',
      '10.0.0.0/255.0.0.0',
      '10.0.0.0/33',
      '10.0.0.0/8/8',
      '10.0.0.0/',
      'fe80::%eth0/64',
      'fe80:::1/128',
      'fe80::1::2/128',
      'fe80::/129',
      'fe80:0:0:0:0:0:0::1/128',
      '1:2:3:4:5:6:7::8/128',
      '192.168.0.1::/64',
    ]) {
      expect(parseLocalCidr(text), text).toEqual({ type: 'malformed' });
    }
  });

  it('should suggest the network without widening it', () => {
    expect(parseLocalCidr('192.168.3.27/23')).toEqual({
      type: 'noncanonical',
      suggested: '192.168.2.0/23',
    });
    expect(parseLocalCidr('fd42::1/64')).toEqual({
      type: 'noncanonical',
      suggested: 'fd42::/64',
    });
    expect(parsePrefix('10.0.0.2/24')).toEqual({ address: [10, 0, 0, 2], prefix: 24 });
  });

  it('should check membership in one address family', () => {
    const range = parseNetwork('192.168.240.0/28');
    const contains = (address: string) =>
      range.type === 'cidr' && cidrContains(range.cidr, parseAddress(address)!);
    expect(contains('192.168.240.15')).toBe(true);
    expect(contains('192.168.240.16')).toBe(false);
    expect(contains('fe80::10')).toBe(false);
  });

  it('should give an address one spelling', () => {
    expect(normalizeAddress('FE80:0000:0000:0000:0000:0000:0000:0010')).toBe('fe80::10');
    expect(normalizeAddress('fd42::192.168.0.1')).toBe('fd42::c0a8:1');
    expect(normalizeAddress('1:0:0:2:0:0:0:3')).toBe('1:0:0:2::3');
    expect(normalizeAddress('1:2:3:0:5:6:7:8')).toBe('1:2:3:0:5:6:7:8');
    expect(normalizeAddress('::')).toBe('::');
    // A mapped address is not the same as the IPv4 address.
    expect(normalizeAddress('::ffff:192.0.2.1')).toBe('::ffff:c000:201');
    for (const text of [
      'resolver.home',
      '',
      '10.77.10.53:53',
      '[fd00::53]',
      'fe80::53%3',
      ' 10.77.10.53',
      '127.00.0.1',
    ]) {
      expect(normalizeAddress(text), text).toBeUndefined();
    }
  });

  it('should keep the prefix length when removing host bits from a condition', () => {
    expect(normalizeIpv4Cidr(' 10.4.200.42/26 ')).toBe('10.4.200.0/26');
    expect(normalizeIpv4Cidr('192.168.122.2/0')).toBe('0.0.0.0/0');
    expect(normalizeIpv4Cidr('10.4.200.42/32')).toBe('10.4.200.42/32');
    for (const text of ['fe80::/64', '10.4.200.42', '256.4.200.42/24', '10.4.200.42/33']) {
      expect(normalizeIpv4Cidr(text), text).toBeUndefined();
    }
  });
});
