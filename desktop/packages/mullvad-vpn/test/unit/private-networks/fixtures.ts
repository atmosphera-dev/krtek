import {
  ImportPreview,
  LocalNetworkAccess,
  LocalRule,
  ToolRoute,
  WireGuardTunnel,
} from '../../../src/shared/private-networks/types';
import { wifiNameFromText } from '../../../src/shared/private-networks/wifi-name';

export const ruleId = '00000000-0000-0000-0000-000000000001';
export const otherRuleId = '00000000-0000-0000-0000-000000000002';
export const tunnelId = 'b0b28095-1f34-48e9-b432-7844a81d7ca5';
export const secretRef = '1084667e-b00b-4dc6-918d-a30f7a8d647c';

export const burrow = wifiNameFromText('Burrow')!;
export const shed = wifiNameFromText('Shed')!;
/** Bytes that aren't text. */
export const binaryName = 'ff00fe';

export function localRule(change: Partial<LocalRule> = {}): LocalRule {
  return {
    id: ruleId,
    name: 'Home',
    enabled: true,
    cidrs: ['192.168.1.0/24'],
    wifiNames: [burrow],
    ...change,
  };
}

export function wireGuardTunnel(change: Partial<WireGuardTunnel> = {}): WireGuardTunnel {
  return {
    id: tunnelId,
    importId: 'first-import',
    enabled: true,
    routeThroughMullvad: false,
    routedPrefixes: ['10.0.0.0/24'],
    conditions: { enabled: false, mode: 'pause-on-match', wifiNames: [], cidrs: [] },
    peerAllowedIps: ['192.168.1.1/32', '10.0.0.0/24'],
    addresses: ['10.0.0.2/32'],
    endpointHost: 'vpn.example.net',
    endpointPort: 51820,
    dnsServers: [],
    amneziaWg: false,
    ...change,
  };
}

export function localNetworkAccess(change: Partial<LocalNetworkAccess> = {}): LocalNetworkAccess {
  return {
    snapshot: 'first',
    enabled: false,
    rules: [],
    skipLocalRulesForExcludedApps: true,
    splitDns: { enabled: false, suffixes: [] },
    tunnels: [],
    supportsSplitDnsPaths: true,
    ...change,
  };
}

export function importPreview(change: Partial<ImportPreview> = {}): ImportPreview {
  return {
    draftId: 'draft-1',
    routedPrefixes: ['192.168.0.0/16'],
    peerAllowedIps: ['0.0.0.0/0'],
    addresses: ['10.8.0.2/32'],
    endpointHost: 'vpn.example.net',
    endpointPort: 51820,
    dnsServers: ['10.8.0.1'],
    dnsSearch: [],
    amneziaWg: false,
    ignored: [],
    ...change,
  };
}

export function toolRoute(change: Partial<ToolRoute> = {}): ToolRoute {
  return {
    kind: 'direct',
    blockReason: 'unspecified',
    captureEpoch: 0,
    networkHandle: 0,
    ...change,
  };
}

/** A promise that the test settles when it wants to. */
export function deferred<T>() {
  let resolve: (value: T) => void = () => undefined;
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise;
  });
  return { promise, resolve };
}
