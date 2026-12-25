import {
  cidrContains,
  normalizeIpv4Cidr,
  parseAddress,
  parseNetwork,
} from '../../../../shared/private-networks/cidr';
import {
  CurrentNetwork,
  WifiName,
  WireGuardConditions,
} from '../../../../shared/private-networks/types';
import { wifiNameFromText } from '../../../../shared/private-networks/wifi-name';

export type ConditionEntryProblem = 'wifi-name-invalid' | 'condition-range-invalid' | 'duplicate';
export type ConditionsProblem = 'pending-entry' | 'no-condition';

export interface ConditionsDraft {
  conditions: WireGuardConditions;
  /** Typed but not added yet. */
  wifiText: string;
  cidrText: string;
  wifiProblem?: ConditionEntryProblem;
  cidrProblem?: ConditionEntryProblem;
}

export function conditionsDraft(conditions: WireGuardConditions): ConditionsDraft {
  return { conditions, wifiText: '', cidrText: '' };
}

export function hasPendingEntry(draft: ConditionsDraft): boolean {
  return draft.wifiText !== '' || draft.cidrText !== '';
}

export function conditionsProblem(draft: ConditionsDraft): ConditionsProblem | undefined {
  const { enabled, wifiNames, cidrs } = draft.conditions;
  if (hasPendingEntry(draft)) {
    return 'pending-entry';
  }
  return enabled && wifiNames.length === 0 && cidrs.length === 0 ? 'no-condition' : undefined;
}

export function withConditions(
  draft: ConditionsDraft,
  change: Partial<WireGuardConditions>,
): ConditionsDraft {
  return { ...draft, conditions: { ...draft.conditions, ...change } };
}

export function typeWifiName(draft: ConditionsDraft, wifiText: string): ConditionsDraft {
  return { ...draft, wifiText, wifiProblem: undefined };
}

export function typeRange(draft: ConditionsDraft, cidrText: string): ConditionsDraft {
  return { ...draft, cidrText, cidrProblem: undefined };
}

/** Adds what was typed. */
export function addTypedWifiName(draft: ConditionsDraft): ConditionsDraft {
  const added = addWifiName(draft, wifiNameFromText(draft.wifiText));
  return added.wifiProblem ? added : { ...added, wifiText: '' };
}

/** Adds a known name and leaves alone what was typed. */
export function addWifiName(draft: ConditionsDraft, wifiName?: WifiName): ConditionsDraft {
  const { wifiNames } = draft.conditions;
  if (wifiName === undefined) {
    return { ...draft, wifiProblem: 'wifi-name-invalid' };
  } else if (wifiNames.includes(wifiName)) {
    return { ...draft, wifiProblem: 'duplicate' };
  }
  return {
    ...withConditions(draft, { wifiNames: [...wifiNames, wifiName] }),
    wifiProblem: undefined,
  };
}

export function addTypedRange(draft: ConditionsDraft): ConditionsDraft {
  const added = addRange(draft, draft.cidrText);
  return added.cidrProblem ? added : { ...added, cidrText: '' };
}

export function addRange(draft: ConditionsDraft, text: string): ConditionsDraft {
  const { cidrs } = draft.conditions;
  const cidr = normalizeIpv4Cidr(text);
  if (cidr === undefined) {
    return { ...draft, cidrProblem: 'condition-range-invalid' };
  } else if (cidrs.includes(cidr)) {
    return { ...draft, cidrProblem: 'duplicate' };
  }
  return { ...withConditions(draft, { cidrs: [...cidrs, cidr] }), cidrProblem: undefined };
}

export function removeWifiName(draft: ConditionsDraft, wifiName: WifiName): ConditionsDraft {
  const wifiNames = draft.conditions.wifiNames.filter((name) => name !== wifiName);
  return { ...withConditions(draft, { wifiNames }), wifiProblem: undefined };
}

export function removeRange(draft: ConditionsDraft, cidr: string): ConditionsDraft {
  const cidrs = draft.conditions.cidrs.filter((range) => range !== cidr);
  return { ...withConditions(draft, { cidrs }), cidrProblem: undefined };
}

export interface ConditionsPreview {
  match: 'match' | 'no-match' | 'unknown' | 'waiting-for-network';
  /** Whether WireGuard would run on this network. */
  connects: boolean;
}

/** What the conditions mean on the current network. The daemon makes the real decision. */
export function previewConditions(
  conditions: WireGuardConditions,
  network?: CurrentNetwork,
): ConditionsPreview {
  if (!conditions.enabled) {
    return { match: 'no-match', connects: true };
  }
  const match = matchConditions(conditions, network);
  const connects = conditions.mode === 'pause-on-match' ? match !== 'match' : match === 'match';
  return { match, connects: match !== 'waiting-for-network' && connects };
}

function matchConditions(
  conditions: WireGuardConditions,
  network?: CurrentNetwork,
): ConditionsPreview['match'] {
  if (network === undefined) {
    return 'waiting-for-network';
  }
  const { transport, wifiName } = network;
  const matchesName = wifiName !== undefined && conditions.wifiNames.includes(wifiName);
  if (matchesName || matchesRange(conditions, network)) {
    return 'match';
  }
  const nameIsMissing =
    transport === 'wifi' && wifiName === undefined && conditions.wifiNames.length > 0;
  return nameIsMissing ? 'unknown' : 'no-match';
}

function matchesRange(conditions: WireGuardConditions, network: CurrentNetwork): boolean {
  if (network.transport !== 'wifi' && network.transport !== 'ethernet') {
    return false;
  }
  const hosts = network.addresses.map((address) => parseAddress(address.split('/')[0]));
  return conditions.cidrs.some((range) => {
    const parsed = parseNetwork(range);
    return (
      parsed.type === 'cidr' &&
      hosts.some((host) => host !== undefined && cidrContains(parsed.cidr, host))
    );
  });
}

/** The range to offer as a condition. Unlike on Android, a cable counts too. */
export function currentSubnet(network?: CurrentNetwork): string | undefined {
  return network?.transport === 'wifi' || network?.transport === 'ethernet'
    ? network.addresses.map(normalizeIpv4Cidr).find((range) => range !== undefined)
    : undefined;
}
