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
  prepareSplitDnsSwitch,
  prepareSwitch,
  prepareTunnelDeletion,
  prepareTunnelSwitch,
  rebaseSplitDnsEditor,
} from '../../../src/renderer/features/private-networks/utils/prepared-change';
import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import { ruleDraftFrom } from '../../../src/renderer/features/private-networks/utils/rule-draft';
import { LocalNetworkAccess } from '../../../src/shared/private-networks/types';
import {
  burrow,
  localNetworkAccess,
  localRule,
  otherRuleId,
  ruleId,
  wireGuardTunnel,
} from './fixtures';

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

  const conditions = withConditions(conditionsDraft(tunnel.conditions), { wifiNames: [burrow] });
  const editedRule = { ...ruleDraftFrom(rule), name: 'Mine' };
  const otherTunnel = { ...tunnel, id: otherRuleId };
  const importedAgain = { ...tunnel, importId: 'second-import' };

  it('should save when something else changed, and keep that', () => {
    expect(prepareRanges(newer, tunnel, rows('10.9.0.0/16'))).toEqual({
      type: 'change',
      policy: {
        ...newer,
        tunnels: [{ ...tunnel, enabled: false, routedPrefixes: ['10.9.0.0/16'] }],
      },
    });
    expect(prepareConditions(newer, policy, conditions)).toEqual({
      type: 'change',
      policy: {
        ...newer,
        tunnels: [{ ...tunnel, enabled: false, conditions: conditions.conditions }],
      },
    });
    const otherRule = { ...rule, id: otherRuleId, cidrs: ['10.20.0.0/24'] };
    const withOther = { ...newer, rules: [rule, otherRule] };
    expect(prepareRule(withOther, rule, editedRule)).toEqual({
      type: 'change',
      policy: { ...withOther, rules: [{ ...rule, name: 'Mine' }, otherRule] },
    });
  });

  it('should report a conflict when the same thing changed', () => {
    const ranges = { ...policy, tunnels: [{ ...tunnel, routedPrefixes: ['10.7.0.0/16'] }] };
    expect(prepareRanges(ranges, tunnel, rows('10.9.0.0/16'))).toEqual(conflict);
    const changed = { ...tunnel.conditions, cidrs: ['192.168.1.0/24'] };
    const conditional = { ...policy, tunnels: [{ ...tunnel, conditions: changed }] };
    expect(prepareConditions(conditional, policy, conditions)).toEqual(conflict);
    expect(prepareRule(newer, rule, editedRule)).toEqual(conflict);
    expect(prepareRule({ ...policy, rules: [] }, rule, editedRule)).toEqual(conflict);
    // Another tunnel has its own ranges and conditions, even if they look the same.
    for (const other of [otherTunnel, importedAgain]) {
      const wanted = { conditions: conditions.conditions, routedPrefixes: ['10.9.0.0/16'] };
      for (const replacement of [other, { ...other, ...wanted }]) {
        const replaced = { ...policy, tunnels: [replacement] };
        expect(prepareRanges(replaced, tunnel, rows('10.9.0.0/16'))).toEqual(conflict);
        expect(prepareConditions(replaced, policy, conditions)).toEqual(conflict);
      }
    }
  });

  it('should have nothing to do when it is already as wanted', () => {
    const unchanged = { type: 'unchanged' };
    const saved = {
      ...policy,
      rules: [{ ...rule, name: 'Mine' }],
      tunnels: [{ ...tunnel, routedPrefixes: ['fd00::/8'], conditions: conditions.conditions }],
    };
    expect(prepareRanges(saved, tunnel, rows('FD00:0::/8'))).toEqual(unchanged);
    expect(prepareConditions(saved, policy, conditions)).toEqual(unchanged);
    expect(prepareRule(saved, rule, editedRule)).toEqual(unchanged);
    expect(prepareRule(saved, undefined, editedRule)).toEqual(unchanged);
    expect(prepareRuleDeletion({ ...policy, rules: [] }, rule)).toEqual(unchanged);
    // Nothing may look as if it worked when nobody knows which one is meant.
    const twins = [
      { ...rule, name: 'A' },
      { ...rule, name: 'B' },
    ];
    expect(prepareRuleDeletion({ ...policy, rules: twins }, rule)).toEqual(conflict);
    expect(prepareTunnelDeletion({ ...policy, tunnels: [] }, tunnel)).toEqual(unchanged);
  });

  it('should delete what was confirmed and nothing else', () => {
    expect(prepareRuleDeletion(newer, rule)).toEqual({
      type: 'change',
      policy: { ...newer, rules: [] },
    });
    expect(prepareTunnelDeletion(newer, tunnel)).toEqual({ type: 'change', policy: newer });
    for (const other of [otherTunnel, importedAgain]) {
      expect(prepareTunnelDeletion({ ...policy, tunnels: [other] }, tunnel)).toEqual(conflict);
    }
  });

  it('should not delete the other rule with the ID when the answer was lost', () => {
    const [a, b] = ['A', 'B'].map((name) => ({ ...rule, name }));
    for (const [shown, other] of [
      [a, b],
      [b, a],
    ]) {
      const before = { ...policy, rules: [a, b] };
      const after = { ...policy, rules: [other] };
      expect(prepareRuleDeletion(before, shown, true)).toEqual({ type: 'change', policy: after });
      expect(prepareRuleDeletion(after, shown, true)).toEqual({ type: 'unchanged' });
      // It was not deleted, but the other one was, by somebody else.
      expect(prepareRuleDeletion({ ...policy, rules: [shown] }, shown, true)).toEqual({
        type: 'change',
        policy: { ...policy, rules: [] },
      });
      // Without a second one, it is the same rule after somebody has edited it.
      expect(prepareRuleDeletion(after, shown)).toEqual({
        type: 'change',
        policy: { ...policy, rules: [] },
      });
    }
  });

  it('should not change a tunnel that took the place of the one that was shown', () => {
    const notSaved = { type: 'problem', problem: 'save-failed' };
    for (const other of [otherTunnel, importedAgain]) {
      const replaced = { ...policy, tunnels: [other] };
      expect(prepareTunnelSwitch(replaced, tunnel, { enabled: true })).toEqual(notSaved);
      expect(prepareTunnelSwitch(replaced, tunnel, { enabled: false })).toEqual(notSaved);
      const off = { ...policy, tunnels: [{ ...other, enabled: false }] };
      expect(prepareTunnelSwitch(off, tunnel, { enabled: false })).toEqual({ type: 'unchanged' });
    }
    const without = { ...policy, tunnels: [] };
    expect(prepareTunnelSwitch(without, tunnel, { enabled: true })).toEqual(notSaved);
    expect(prepareTunnelSwitch(without, tunnel, { enabled: false })).toEqual({
      type: 'unchanged',
    });
    expect(prepareRanges(without, tunnel, rows('10.9.0.0/16'))).toEqual(notSaved);
    expect(prepareConditions(without, policy, conditions)).toEqual(notSaved);
  });
});

describe('Switches', () => {
  it('should change one setting', () => {
    expect(prepareTunnelSwitch(policy, tunnel, { enabled: false })).toEqual({
      type: 'change',
      policy: { ...policy, tunnels: [{ ...tunnel, enabled: false }] },
    });
    expect(prepareTunnelSwitch(policy, tunnel, { enabled: true })).toEqual({
      type: 'unchanged',
    });
  });

  it('should work beside a damaged rule, which can be deleted but not turned on', () => {
    const long = { ...rule, id: otherRuleId, name: 'n'.repeat(65), enabled: false };
    const damaged = { ...policy, rules: [rule, long] };
    expect(prepareSwitch(damaged, (policy) => ({ ...policy, enabled: true }))).toEqual({
      type: 'change',
      policy: { ...damaged, enabled: true },
    });
    expect(prepareRuleDeletion(damaged, long)).toEqual({
      type: 'change',
      policy: { ...damaged, rules: [rule] },
    });
    const turnOn = (policy: LocalNetworkAccess) => ({
      ...policy,
      rules: [rule, { ...long, enabled: true }],
    });
    expect(prepareSwitch(damaged, turnOn)).toEqual({ type: 'problem', problem: 'invalid-rule' });
  });

  it('should turn on split DNS only when its settings are complete', () => {
    const splitDns = { enabled: false, suffixes: ['home.'], localRuleId: ruleId };
    const incomplete = { ...policy, splitDns };
    expect(prepareSplitDnsSwitch(incomplete, true)).toEqual({
      type: 'problem',
      problem: 'split-dns-incomplete',
    });
    const complete = { ...policy, splitDns: { ...splitDns, resolver: '192.168.1.1' } };
    expect(prepareSplitDnsSwitch(complete, true)).toMatchObject({
      type: 'change',
      policy: { splitDns: { enabled: true, resolver: '192.168.1.1' } },
    });
    expect(prepareSplitDnsSwitch(complete, false)).toEqual({ type: 'unchanged' });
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

  it('should not take incomplete settings for saved ones', () => {
    // Without a rule or a tunnel nothing is filled in for the user.
    const splitDns = { enabled: false, suffixes: ['home.'] };
    const stored = localNetworkAccess({ splitDns });
    const opened = openSplitDnsEditor(stored);
    const respelled = { ...opened, draft: { ...opened.draft, domains: rows('HOME') } };
    expect(prepareSplitDns(stored, respelled)).toMatchObject({ type: 'problem' });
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
    // The new rule counts, too, if there are more of them now.
    const id = (index: number) => `00000000-0000-0000-0001-${`${index}`.padStart(12, '0')}`;
    const full = Array.from({ length: 64 }, (_, index) => localRule({ id: id(index) }));
    expect(prepareSplitDns({ ...lost, rules: full }, state).type).toBe('problem');
    expect(prepareSplitDns({ ...lost, rules: full.slice(1) }, state).type).toBe('change');
    expect(isSplitDnsEditorDirty(state)).toBe(true);
    expect(prepareSplitDns(lost, state)).toMatchObject({
      type: 'change',
      policy: { rules: [rule], splitDns: { localRuleId: ruleId, path: 'local' } },
    });
    // Saved before, but the answer was lost.
    expect(prepareSplitDns({ ...lost, rules: [rule] }, state)).toMatchObject({
      type: 'change',
      policy: { rules: [rule], splitDns: { path: 'local' } },
    });
    const saved = { ...lost, rules: [rule], splitDns: { ...splitDns, path: 'local' as const } };
    expect(prepareSplitDns(saved, state)).toEqual({ type: 'unchanged' });
    // The rule was edited since.
    const edited = { ...lost, snapshot: 'second', rules: [{ ...rule, name: 'Other' }] };
    expect(prepareSplitDns(edited, state)).toEqual(conflict);
    expect(prepareSplitDns(edited, rebaseSplitDnsEditor(edited, state))).toMatchObject({
      type: 'change',
      policy: { snapshot: 'second', rules: [rule] },
    });
  });
});
