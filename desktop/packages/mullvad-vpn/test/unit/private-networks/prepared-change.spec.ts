import { describe, expect, it } from 'vitest';

import {
  conditionsDraft,
  typeWifiName,
  withConditions,
} from '../../../src/renderer/features/private-networks/utils/conditions';
import {
  isSplitDnsEditorDirty,
  openSplitDnsEditor,
  prepareConditions,
  prepareRanges,
  prepareRule,
  prepareRuleDeletion,
  prepareSplitDns,
  prepareSwitch,
  prepareTunnelSwitch,
  rebaseSplitDnsEditor,
} from '../../../src/renderer/features/private-networks/utils/prepared-change';
import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import { ruleDraftFrom } from '../../../src/renderer/features/private-networks/utils/rule-draft';
import { burrow, localNetworkAccess, localRule, ruleId, wireGuardTunnel } from './fixtures';

const rule = localRule();
const tunnel = wireGuardTunnel();
const policy = localNetworkAccess({ rules: [rule], tunnels: [tunnel] });
const conflict = { type: 'problem', problem: 'conflict' };
const rows = (...texts: string[]) => texts.map(createRow);

describe('Changes to settings that changed in the meantime', () => {
  const newer = {
    ...policy,
    snapshot: 'second',
    tunnels: [{ ...tunnel, enabled: false }],
    rules: [{ ...rule, name: 'Changed' }],
  };

  it('should report a conflict from every editor and never merge', () => {
    const conditions = withConditions(conditionsDraft(tunnel.conditions), { wifiNames: [burrow] });
    expect(prepareRanges(newer, tunnel, rows('10.9.0.0/16'))).toEqual(conflict);
    expect(prepareConditions(newer, policy, conditions)).toEqual(conflict);
    expect(prepareRule(newer, rule, ruleDraftFrom(rule))).toEqual(conflict);
    expect(prepareRuleDeletion(newer, rule)).toEqual(conflict);
  });

  it('should save against the settings that were read last', () => {
    // Only the rules changed, which the ranges editor didn't show.
    const other = { ...newer, tunnels: [tunnel] };
    expect(prepareRanges(other, tunnel, rows('10.9.0.0/16'))).toMatchObject({
      type: 'change',
      policy: { snapshot: 'second', rules: other.rules },
    });
  });
});

describe('Switches', () => {
  it('should change one setting', () => {
    expect(prepareTunnelSwitch(policy, { enabled: false })).toEqual({
      type: 'change',
      policy: { ...policy, tunnels: [{ ...tunnel, enabled: false }] },
    });
    expect(prepareTunnelSwitch(policy, { enabled: true })).toEqual({ type: 'unchanged' });
  });

  it('should not touch invalid settings', () => {
    const invalid = { ...policy, rules: [rule, rule] };
    const update = () => ({ ...invalid, enabled: true });
    expect(prepareSwitch(invalid, update)).toEqual({ type: 'unchanged' });
    // A confirmed deletion must not look as if it worked.
    expect(prepareRuleDeletion(invalid, rule)).toEqual({
      type: 'problem',
      problem: 'invalid-rule',
    });
  });
});

describe('Editors', () => {
  it('should name what has to be corrected', () => {
    expect(prepareRanges(policy, tunnel, rows('0.0.0.0/0'))).toEqual({
      type: 'problem',
      problem: 'default-route',
    });
    expect(prepareRanges(policy, tunnel, rows('192.168.1.0/24'))).toEqual({
      type: 'problem',
      problem: 'range-is-local',
    });
    const typed = typeWifiName(conditionsDraft(tunnel.conditions), 'Sh');
    expect(prepareConditions(policy, policy, typed)).toEqual({
      type: 'problem',
      problem: 'pending-entry',
    });
    const draft = { ...ruleDraftFrom(rule), ranges: rows('8.8.8.8/32') };
    expect(prepareRule(policy, rule, draft)).toEqual({ type: 'problem', problem: 'invalid-rule' });
  });

  it('should close without saving when nothing changed', () => {
    expect(prepareRanges(policy, tunnel, rows('10.0.0.0/24', ''))).toEqual({ type: 'unchanged' });
    const conditions = conditionsDraft(tunnel.conditions);
    expect(prepareConditions(policy, policy, conditions)).toEqual({ type: 'unchanged' });
    expect(prepareRule(policy, rule, ruleDraftFrom(rule))).toEqual({ type: 'unchanged' });
  });

  it('should save clearing all ranges', () => {
    expect(prepareRanges(policy, tunnel, [])).toMatchObject({
      type: 'change',
      policy: { tunnels: [{ routedPrefixes: [] }] },
    });
  });
});

describe('Split DNS editor', () => {
  const splitDns = {
    enabled: true,
    suffixes: ['home.'],
    resolver: '192.168.1.1',
    localRuleId: ruleId,
  };
  const configured = { ...policy, splitDns };

  it('should turn on with the first save', () => {
    const opened = openSplitDnsEditor({ ...policy, tunnels: [] });
    expect(opened.fresh).toBe(true);
    expect(isSplitDnsEditorDirty(opened)).toBe(false);
    const filled = {
      ...opened,
      draft: { ...opened.draft, domains: rows('home'), resolver: '192.168.1.1' },
    };
    expect(isSplitDnsEditorDirty(filled)).toBe(true);
    expect(prepareSplitDns({ ...policy, tunnels: [] }, filled)).toMatchObject({
      type: 'change',
      policy: { splitDns: { ...splitDns, path: 'local' } },
    });
  });

  it('should report the first field to correct', () => {
    const opened = openSplitDnsEditor(configured);
    const incomplete = { ...opened, draft: { ...opened.draft, domains: [], enabled: false } };
    expect(prepareSplitDns(configured, incomplete)).toEqual({
      type: 'problem',
      problem: 'missing-domain',
    });
  });

  it('should need a second save after a conflict', () => {
    const opened = openSplitDnsEditor(configured);
    const edited = { ...opened, draft: { ...opened.draft, domains: rows('lan') } };
    const newer = {
      ...configured,
      snapshot: 'second',
      splitDns: { ...splitDns, suffixes: ['other.'] },
    };
    expect(prepareSplitDns(newer, edited)).toEqual(conflict);
    const rebased = rebaseSplitDnsEditor(newer, edited);
    expect(rebased.draft).toBe(edited.draft);
    expect(prepareSplitDns(newer, rebased)).toMatchObject({
      type: 'change',
      policy: { snapshot: 'second', splitDns: { suffixes: ['lan.'] } },
    });
  });

  it('should open with everything that is stored when it is turned on', () => {
    const incomplete = { ...policy, splitDns: { enabled: false, suffixes: ['home.'] } };
    const opened = openSplitDnsEditor(incomplete, { turnOn: true });
    expect(opened.draft.enabled).toBe(true);
    expect(opened.draft.domains[0].text).toBe('home');
    expect(isSplitDnsEditorDirty(opened)).toBe(true);
  });

  it('should repair settings together with the rule that they need', () => {
    const lost = localNetworkAccess({ splitDns });
    const state = openSplitDnsEditor(lost, { stagedRule: rule });
    expect(isSplitDnsEditorDirty(state)).toBe(true);
    expect(prepareSplitDns(lost, state)).toMatchObject({
      type: 'change',
      policy: { rules: [rule], splitDns: { localRuleId: ruleId, path: 'local' } },
    });
    expect(prepareSplitDns({ ...lost, rules: [rule] }, state)).toEqual(conflict);
  });
});
