import { describe, expect, it } from 'vitest';

import {
  addRange,
  addTypedRange,
  addTypedWifiName,
  addWifiName,
  conditionsDraft,
  conditionsProblem,
  currentSubnet,
  previewConditions,
  removeRange,
  removeWifiName,
  typeRange,
  typeWifiName,
} from '../../../src/renderer/features/private-networks/utils/conditions';
import {
  defaultRoutes,
  initialRanges,
  rangeRowProblem,
  rangesOutside,
  rangesProblem,
  suggestedRange,
} from '../../../src/renderer/features/private-networks/utils/ranges';
import {
  createRow,
  removeRow,
  replaceRow,
  rowTexts,
  splitRanges,
} from '../../../src/renderer/features/private-networks/utils/rows';
import {
  fillWifiName,
  newRuleDraft,
  ruleDraftFrom,
  ruleFromDraft,
  ruleRangeProblem,
  sameRuleDraft,
  suggestedRuleRange,
  typeRuleWifiName,
  wifiRow,
} from '../../../src/renderer/features/private-networks/utils/rule-draft';
import { CurrentNetwork, WireGuardConditions } from '../../../src/shared/private-networks/types';
import { wifiNameFromText } from '../../../src/shared/private-networks/wifi-name';
import { binaryName, burrow, importPreview, localNetworkAccess, localRule, shed } from './fixtures';

describe('Rows', () => {
  it('should keep the other rows in place when a list is pasted', () => {
    const [first, last] = [createRow(), createRow('10.0.0.0/24')];
    const rows = replaceRow(
      [first, last],
      first.id,
      splitRanges('192.168.1.0/24, bad\n172.16.4.0/24'),
    );
    expect(rowTexts(rows)).toEqual(['192.168.1.0/24', 'bad', '172.16.4.0/24', '10.0.0.0/24']);
    expect(rows[0].id).toBe(first.id);
    expect(rows[3]).toBe(last);
    expect(removeRow(rows, first.id)).toHaveLength(3);
    expect(splitRanges(' 10.0.0.0/8 ')).toEqual([' 10.0.0.0/8 ']);
  });
});

describe('Routed ranges', () => {
  it('should suggest a range only for a profile without one', () => {
    expect(suggestedRange(['fd00::2/128', '10.8.0.2/32'])).toBe('10.8.0.0/24');
    expect(suggestedRange(['fd00::2/128'])).toBe('fd00::/64');
    expect(suggestedRange([])).toBeUndefined();
  });

  it('should find the ranges that the peer does not let through', () => {
    // The same as in the CLI, mullvad-cli/src/cmds/wireguard.rs.
    const allowed = ['192.168.50.0/25', '192.168.50.128/25', '192.168.60.0/25', 'fd50::/64'];
    // Two halves together are the whole.
    const covered = ['192.168.50.0/24', '192.168.50.7/32', 'fd50::7/128'];
    expect(rangesOutside(covered, allowed)).toEqual([]);
    expect(rangesOutside(['192.168.60.0/24'], allowed)).toEqual(['192.168.60.128/25']);
    expect(rangesOutside(['10.0.0.0/8', 'fd60::/64'], allowed)).toEqual([
      '10.0.0.0/8',
      'fd60::/64',
    ]);
    expect(rangesOutside(['10.0.0.0/8'], ['0.0.0.0/1', '128.0.0.0/1'])).toEqual([]);
    // What is not a range has its own message.
    expect(rangesOutside(['', '10.0'], allowed)).toEqual([]);
    expect(initialRanges(importPreview())).toEqual(['192.168.0.0/16']);
    expect(initialRanges(importPreview({ routedPrefixes: [] }))).toEqual(['10.8.0.0/24']);
    expect(defaultRoutes(['0.0.0.0/0', '10.0.0.0/8', '::/0'])).toEqual(['0.0.0.0/0', '::/0']);
  });

  it('should find the first range that can not be used', () => {
    const policy = localNetworkAccess({ rules: [localRule({ cidrs: ['fd00::/64'] })] });
    const problem = (...ranges: string[]) => rangesProblem(ranges, policy);
    expect(problem('10.0.0.0/8', '10.1.0.0/16')).toBeUndefined();
    expect(problem()).toBeUndefined();
    expect(problem('10.0.0.1/8')).toBe('range-invalid');
    expect(problem('')).toBe('range-invalid');
    expect(problem('0.0.0.0/0')).toBe('default-route');
    expect(problem('fd00:0::/64')).toBe('range-is-local');
    expect(problem('fd00:0::/63')).toBeUndefined();
    expect(problem('fd01::/64', 'fd01:0::/64')).toBe('range-duplicate');
    expect(rangeRowProblem('')).toBeUndefined();
    expect(rangeRowProblem('::/0')).toBe('default-route');
  });
});

// The same cases as Android's HomeConditionsDraftTest.
describe('Auto-switch conditions', () => {
  const conditions = (change: Partial<WireGuardConditions> = {}): WireGuardConditions => ({
    enabled: true,
    mode: 'pause-on-match',
    wifiNames: [],
    cidrs: [],
    ...change,
  });

  it('should add exact names and networks without losing what is typed', () => {
    const empty = conditionsDraft(conditions());
    expect(conditionsProblem(empty)).toBe('no-condition');
    expect(conditionsProblem(conditionsDraft(conditions({ enabled: false })))).toBeUndefined();
    expect(addTypedWifiName(empty).wifiProblem).toBe('wifi-name-invalid');

    const typed = typeWifiName(empty, ' Home Wi-Fi ');
    expect(conditionsProblem(typed)).toBe('pending-entry');
    const named = addTypedWifiName(typed);
    expect(named.conditions.wifiNames).toEqual([wifiNameFromText(' Home Wi-Fi ')]);
    expect(named.wifiText).toBe('');
    expect(conditionsProblem(named)).toBeUndefined();
    expect(addTypedWifiName(typeWifiName(named, ' Home Wi-Fi ')).wifiProblem).toBe('duplicate');
    expect(addTypedWifiName(typeWifiName(named, ' home wi-fi ')).conditions.wifiNames).toHaveLength(
      2,
    );

    expect(addTypedRange(typeRange(named, 'nope')).cidrProblem).toBe('condition-range-invalid');
    const ranged = addTypedRange(typeRange(named, '10.4.200.42/26'));
    expect(ranged.conditions.cidrs).toEqual(['10.4.200.0/26']);
    const duplicate = addTypedRange(typeRange(ranged, '10.4.200.61/26'));
    expect(duplicate.cidrProblem).toBe('duplicate');
    expect(duplicate.cidrText).toBe('10.4.200.61/26');
  });

  it('should add the current network next to what is typed', () => {
    const typed = typeRange(typeWifiName(conditionsDraft(conditions()), 'Sh'), '10.');
    const added = addRange(addWifiName(typed, burrow), '192.168.1.0/24');
    expect(added).toMatchObject({ wifiText: 'Sh', cidrText: '10.' });
    expect(removeWifiName(added, burrow).conditions.wifiNames).toEqual([]);
    expect(removeRange(added, '192.168.1.0/24').conditions.cidrs).toEqual([]);
  });

  it('should predict what happens on the current network', () => {
    const wifi: CurrentNetwork = { transport: 'wifi', addresses: ['10.4.200.42/26'] };
    const pause = conditions({ wifiNames: [burrow], cidrs: ['10.4.200.42/32'] });
    const connect = { ...pause, mode: 'connect-only-on-match' as const };
    const withoutAddress = { ...wifi, addresses: [] };
    expect(previewConditions(pause, wifi)).toEqual({ match: 'match', connects: false });
    expect(previewConditions(connect, wifi)).toEqual({ match: 'match', connects: true });
    expect(previewConditions(pause, withoutAddress)).toEqual({ match: 'unknown', connects: true });
    expect(previewConditions(connect, withoutAddress).connects).toBe(false);
    expect(previewConditions(pause, { ...withoutAddress, wifiName: burrow }).match).toBe('match');
    expect(previewConditions(pause, { ...withoutAddress, wifiName: shed }).match).toBe('no-match');
    expect(previewConditions(connect, { ...wifi, transport: 'cellular' })).toEqual({
      match: 'no-match',
      connects: false,
    });
    expect(previewConditions({ ...pause, enabled: false }, wifi).connects).toBe(true);
    expect(previewConditions({ ...connect, enabled: false }, undefined).connects).toBe(true);
    expect(previewConditions(pause, undefined)).toEqual({
      match: 'waiting-for-network',
      connects: false,
    });
  });

  it('should offer the network of a cable as well', () => {
    const addresses = ['fd00::2/64', '192.168.1.40/24'];
    expect(currentSubnet({ transport: 'wifi', addresses })).toBe('192.168.1.0/24');
    expect(currentSubnet({ transport: 'ethernet', addresses })).toBe('192.168.1.0/24');
    expect(currentSubnet({ transport: 'cellular', addresses })).toBeUndefined();
    expect(currentSubnet(undefined)).toBeUndefined();
  });
});

// The same cases as Android's LocalRuleDraftTest and ConnectedWifiDraftTest.
describe('Rule draft', () => {
  const draft = { ...newRuleDraft(), ranges: [createRow('192.168.1.0/24')] };

  it('should give back the rule that it was opened with', () => {
    const rule = localRule({ enabled: false, wifiNames: [burrow, binaryName] });
    expect(ruleFromDraft(ruleDraftFrom(rule))).toEqual(rule);
  });

  it('should take a typed name literally, also when it looks like bytes', () => {
    const text = '  café, office  ';
    const named = { ...draft, wifiNames: [createRow(text)] };
    expect(ruleFromDraft(named)?.wifiNames).toEqual([wifiNameFromText(text)]);

    const opened = { ...draft, wifiNames: [wifiRow(binaryName)] };
    expect(opened.wifiNames[0].text).toBe('ff00fe');
    expect(ruleFromDraft(opened)?.wifiNames).toEqual([binaryName]);
    const typed = typeRuleWifiName(opened, opened.wifiNames[0].id, 'ff00fe');
    expect(ruleFromDraft(typed)?.wifiNames).toEqual([wifiNameFromText('ff00fe')]);
  });

  it('should suggest the network and reject what is not local', () => {
    const ranges = (...texts: string[]) => ({ ...draft, ranges: texts.map(createRow) });
    expect(suggestedRuleRange(ranges('192.168.1.42/24'))).toBe('192.168.1.0/24');
    for (const text of ['192.168.1.42/24', '8.8.8.8/32', 'not an address']) {
      expect(ruleFromDraft(ranges(text)), text).toBeUndefined();
      expect(ruleRangeProblem(text)).toBe('range-invalid');
    }
    expect(ruleFromDraft(ranges('10.0.0.0/8', ''))?.cidrs).toEqual(['10.0.0.0/8']);
    expect(ruleFromDraft(ranges(...new Array<string>(33).fill('10.0.0.0/8')))).toBeUndefined();
    expect(ruleFromDraft(ranges(''))).toBeUndefined();
    expect(ruleFromDraft({ ...ranges(''), enabled: false })).toBeDefined();
  });

  it('should not save an empty Wi-Fi field as a rule for any network', () => {
    expect(ruleFromDraft({ ...draft, wifiNames: [createRow()] })).toBeUndefined();
    expect(ruleFromDraft(draft)?.wifiNames).toEqual([]);
  });

  it('should notice changes but not new row IDs', () => {
    const opened = ruleDraftFrom(localRule());
    expect(sameRuleDraft(opened, { ...ruleDraftFrom(localRule()) })).toBe(true);
    expect(sameRuleDraft(opened, { ...opened, ranges: [...opened.ranges, createRow()] })).toBe(
      true,
    );
    expect(sameRuleDraft(opened, { ...opened, name: 'Other' })).toBe(false);
  });

  it('should fill in the connected network once and only where there is room', () => {
    const empty = { ...draft, wifiNames: [createRow('Shed'), createRow()] };
    const filled = fillWifiName(empty, binaryName)!;
    expect(filled.wifiNames.map(({ id }) => id)).toEqual(empty.wifiNames.map(({ id }) => id));
    expect(ruleFromDraft(filled)?.wifiNames).toEqual([shed, binaryName]);
    expect(fillWifiName(filled, binaryName)).toBe(filled);
    expect(fillWifiName(filled, burrow)?.wifiNames).toHaveLength(3);
    const full = { ...draft, wifiNames: Array.from({ length: 16 }, (_, i) => createRow(`${i}`)) };
    expect(fillWifiName(full, burrow)).toBeUndefined();
  });
});
