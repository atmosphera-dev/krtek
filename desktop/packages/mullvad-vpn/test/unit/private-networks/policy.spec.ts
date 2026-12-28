import { describe, expect, it } from 'vitest';

import {
  canSwitchTunnel,
  policyCondition,
  policyProblem,
  sameRule,
  splitDnsNeedsAttention,
  withoutRule,
  withRule,
  withTunnel,
} from '../../../src/renderer/features/private-networks/utils/policy';
import { sameValue } from '../../../src/renderer/features/private-networks/utils/same-value';
import {
  binaryName,
  localNetworkAccess,
  localRule,
  otherRuleId,
  shed,
  wireGuardTunnel,
} from './fixtures';

const rule = localRule();
const other = localRule({ id: otherRuleId, name: 'Workshop', wifiNames: [shed] });

// The same cases as Android's LocalNetworkAccessTest and LocalRuleMutationsTest.
describe('Local network settings', () => {
  it('should enforce the limits, also for rules that are off', () => {
    const boundary = localRule({
      enabled: false,
      name: '😀'.repeat(64),
      cidrs: new Array<string>(32).fill('10.0.0.0/8'),
      wifiNames: new Array<string>(16).fill('00'),
    });
    const problem = (change: object) =>
      policyProblem(localNetworkAccess({ rules: [{ ...boundary, ...change }] }));
    expect(problem({})).toBeUndefined();
    expect(problem({ name: '船'.repeat(65) })).toBe('name-too-long');
    expect(problem({ cidrs: [...boundary.cidrs, '10.0.0.0/8'] })).toBe('too-many-ranges');
    expect(problem({ wifiNames: [...boundary.wifiNames, '00'] })).toBe('too-many-wifi-names');
    expect(problem({ cidrs: [] })).toBeUndefined();
    expect(problem({ cidrs: [], enabled: true })).toBe('enabled-rule-without-ranges');

    const rules = Array.from({ length: 64 }, (_, id) => ({ ...boundary, id: `${id}` }));
    expect(policyProblem(localNetworkAccess({ rules }))).toBeUndefined();
    expect(policyProblem(localNetworkAccess({ rules: [...rules, boundary] }))).toBe(
      'too-many-rules',
    );
    expect(policyProblem(localNetworkAccess({ rules: [rule, rule] }))).toBe('duplicate-rule');
  });

  it('should tell what can be done with the stored settings', () => {
    const splitDns = { enabled: true, suffixes: [] };
    expect(policyCondition(undefined)).toBe('loading');
    expect(policyCondition('unreadable')).toBe('unreadable');
    expect(policyCondition(localNetworkAccess())).toBe('ready');
    const tunnels = [wireGuardTunnel(), wireGuardTunnel({ id: otherRuleId })];
    expect(policyCondition(localNetworkAccess({ tunnels, splitDns }))).toBe('invalid');
    expect(policyCondition(localNetworkAccess({ splitDns }))).toBe('split-dns-invalid');
    expect(policyCondition(localNetworkAccess({ splitDns, rules: [rule, rule] }))).toBe('invalid');
  });

  it('should ask for attention when split DNS is not what was set up', () => {
    for (const state of ['off', 'changing', 'active', undefined] as const) {
      expect(splitDnsNeedsAttention('ready', state)).toBe(false);
      expect(splitDnsNeedsAttention('split-dns-invalid', state)).toBe(true);
      expect(splitDnsNeedsAttention('unreadable', state)).toBe(true);
    }
    expect(splitDnsNeedsAttention('ready', 'port-in-use')).toBe(true);
    expect(splitDnsNeedsAttention('ready', 'failed')).toBe(true);
  });

  it('should not turn on a tunnel that has lost its keys', () => {
    expect(canSwitchTunnel({ enabled: false }, { type: 'keys-unavailable' })).toBe(false);
    expect(canSwitchTunnel({ enabled: true }, { type: 'keys-unavailable' })).toBe(true);
    for (const state of [{ type: 'inactive' }, { type: 'failed' }, undefined] as const) {
      expect(canSwitchTunnel({ enabled: false }, state)).toBe(true);
    }
  });

  it('should change only what was asked of the tunnel', () => {
    const tunnel = wireGuardTunnel();
    const policy = localNetworkAccess({ rules: [rule], tunnels: [tunnel] });
    expect(withTunnel(policy, { enabled: false })).toEqual({
      ...policy,
      tunnels: [{ ...tunnel, enabled: false }],
    });
    expect(withTunnel(policy, { enabled: true })).toBeUndefined();
    expect(withTunnel(localNetworkAccess(), { enabled: true })).toBeUndefined();
  });
});

describe('Rule changes', () => {
  const policy = localNetworkAccess({ enabled: true, rules: [rule, other] });
  const edited = { ...rule, name: 'Edited' };

  it('should keep the order and the other settings', () => {
    expect(withRule(policy, rule, edited)).toEqual({ ...policy, rules: [edited, other] });
  });

  it('should refuse to edit a rule that changed or is gone', () => {
    expect(withRule({ ...policy, rules: [edited] }, rule, edited)).toBeUndefined();
    expect(withRule({ ...policy, rules: [other] }, rule, edited)).toBeUndefined();
    expect(withRule(policy, other, edited)).toBeUndefined();
  });

  it('should add a rule only when its ID is free', () => {
    expect(withRule(policy, undefined, edited)).toBeUndefined();
    const without = { ...policy, rules: [other] };
    expect(withRule(without, undefined, edited)?.rules).toEqual([other, edited]);
  });

  it('should compare Wi-Fi names by their bytes', () => {
    const stored = { ...rule, wifiNames: [binaryName] };
    // The name that reads "ff00fe" is a different network.
    const typed = { ...rule, wifiNames: ['666630306665'] };
    expect(sameRule(stored, { ...stored })).toBe(true);
    expect(sameRule(stored, typed)).toBe(false);
  });

  it('should know a rule again that the daemon has cleaned up', () => {
    const twice = { ...rule, cidrs: [...rule.cidrs, ...rule.cidrs] };
    expect(sameRule(twice, rule)).toBe(true);
    expect(sameRule(edited, rule)).toBe(false);
    expect(sameRule(undefined, rule)).toBe(false);
  });

  it('should delete only the rule that the user was asked about', () => {
    expect(withoutRule(policy, rule.id)?.rules).toEqual([other]);
    // It is the same one after somebody else has edited it.
    expect(withoutRule({ ...policy, rules: [edited] }, rule.id)?.rules).toEqual([]);
    expect(withoutRule({ ...policy, rules: [other] }, rule.id)).toBeUndefined();
  });
});

describe('sameValue', () => {
  it('should compare by content', () => {
    expect(sameValue({ a: [1, { b: undefined }] }, { a: [1, {}] })).toBe(true);
    expect(sameValue({ a: [1, 2] }, { a: [2, 1] })).toBe(false);
    expect(sameValue([1], [1, undefined])).toBe(false);
    expect(sameValue([], {})).toBe(false);
    expect(sameValue(undefined, {})).toBe(false);
    expect(sameValue(null, undefined)).toBe(false);
  });
});
