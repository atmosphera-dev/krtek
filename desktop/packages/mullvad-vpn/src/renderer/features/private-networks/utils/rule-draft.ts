import { formatCidr, parseLocalCidr } from '../../../../shared/private-networks/cidr';
import { LocalRule, WifiName } from '../../../../shared/private-networks/types';
import {
  wifiNameExactText,
  wifiNameFromText,
  wifiNameText,
} from '../../../../shared/private-networks/wifi-name';
import { maxWifiNamesPerRule, ruleProblem } from './policy';
import { createRow, Row, rowTexts } from './rows';
import { sameValue } from './same-value';

/** A name that can't be typed keeps its exact bytes until the user changes the field. */
export interface WifiRow extends Row {
  exactName?: WifiName;
}

export interface RuleDraft {
  id: string;
  name: string;
  enabled: boolean;
  ranges: Row[];
  wifiNames: WifiRow[];
}

export function newRuleDraft(): RuleDraft {
  return { id: crypto.randomUUID(), name: '', enabled: true, ranges: [], wifiNames: [] };
}

export function ruleDraftFrom(rule: LocalRule): RuleDraft {
  return {
    id: rule.id,
    name: rule.name,
    enabled: rule.enabled,
    ranges: rule.cidrs.map(createRow),
    wifiNames: rule.wifiNames.map(wifiRow),
  };
}

export function wifiRow(name: WifiName): WifiRow {
  const text = wifiNameText(name);
  return wifiNameExactText(name) === text
    ? createRow(text)
    : { ...createRow(text), exactName: name };
}

function wifiRowName(row: WifiRow): WifiName | undefined {
  return row.exactName ?? wifiNameFromText(row.text);
}

export function typeRuleWifiName(draft: RuleDraft, id: string, text: string): RuleDraft {
  const wifiNames = draft.wifiNames.map((row) => (row.id === id ? { id, text } : row));
  return { ...draft, wifiNames };
}

/** The rule to save, or undefined if a field has to be corrected first. */
export function ruleFromDraft(draft: RuleDraft): LocalRule | undefined {
  const cidrs = rowTexts(draft.ranges).map((text) => parseLocalCidr(text.trim()));
  const wifiNames = draft.wifiNames.map(wifiRowName);
  // An empty Wi-Fi field is refused, since without a name the rule would apply everywhere.
  if (cidrs.some((cidr) => cidr.type !== 'cidr') || wifiNames.includes(undefined)) {
    return undefined;
  }
  const rule: LocalRule = {
    id: draft.id,
    name: draft.name,
    enabled: draft.enabled,
    cidrs: cidrs.flatMap((cidr) => (cidr.type === 'cidr' ? [formatCidr(cidr.cidr)] : [])),
    wifiNames: wifiNames.filter((name) => name !== undefined),
  };
  return ruleProblem(rule) === undefined ? rule : undefined;
}

export function ruleRangeProblem(text: string): 'range-invalid' | undefined {
  return text !== '' && parseLocalCidr(text.trim()).type !== 'cidr' ? 'range-invalid' : undefined;
}

/** The network to use instead of the first range that is an address in a network. */
export function suggestedRuleRange(draft: RuleDraft): string | undefined {
  return rowTexts(draft.ranges)
    .map((text) => parseLocalCidr(text.trim()))
    .find((cidr) => cidr.type === 'noncanonical')?.suggested;
}

/** Empty fields that were only opened don't count as a change. */
export function sameRuleDraft(a: RuleDraft, b: RuleDraft): boolean {
  const content = (draft: RuleDraft) => ({
    ...draft,
    ranges: rowTexts(draft.ranges),
    wifiNames: draft.wifiNames.map(({ text, exactName }) => ({ text, exactName })),
  });
  return sameValue(content(a), content(b));
}

/** Puts the connected network in the first empty field, or undefined when there is no room. */
export function fillWifiName(draft: RuleDraft, name: WifiName): RuleDraft | undefined {
  const { wifiNames } = draft;
  const empty = wifiNames.findIndex((row) => row.text === '');
  if (wifiNames.some((row) => wifiRowName(row) === name)) {
    return draft;
  } else if (empty >= 0) {
    const filled = { ...wifiRow(name), id: wifiNames[empty].id };
    return { ...draft, wifiNames: wifiNames.map((row, i) => (i === empty ? filled : row)) };
  }
  return wifiNames.length < maxWifiNamesPerRule
    ? { ...draft, wifiNames: [...wifiNames, wifiRow(name)] }
    : undefined;
}
