import * as grpc from '@grpc/grpc-js';
import { createHash } from 'crypto';
import * as grpcTypes from 'management-interface/management-interface/grpc-types';

import {
  normalizeAddress,
  normalizeIpv4Cidr,
  parseLocalCidr,
  parsePrefix,
} from '../../shared/private-networks/cidr';
import {
  BlockedDnsReason,
  ConnectedWifi,
  CurrentNetwork,
  DeleteTunnelError,
  DnsCheckAnswer,
  ImportConfirmation,
  ImportError,
  ImportPreview,
  LocalForwarding,
  LocalGuard,
  LocalNetworkAccess,
  LocalNetworkAccessReading,
  LocalNetworkStatus,
  LocalRule,
  LocalRuleInactiveReason,
  LocalRuleState,
  ManualTunnelInput,
  PauseReason,
  PolicyChangeError,
  SaveProblem,
  SettingFault,
  SplitDnsPath,
  SplitDnsPolicy,
  SplitDnsState,
  Support,
  ToolBlockReason,
  ToolError,
  ToolRoute,
  ToolRouteKind,
  UnprotectedReason,
  WifiUnknownReason,
  WireGuardConditions,
  WireGuardProblem,
  WireGuardState,
  WireGuardStatus,
  WireGuardTunnel,
} from '../../shared/private-networks/types';
import {
  wifiNameBytes,
  wifiNameFromBytes,
  wifiNameFromHex,
} from '../../shared/private-networks/wifi-name';

const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const PUBLIC_KEY_BYTES = 32;
const MAX_UINT16 = 0xffff;
// The last second that a JavaScript date can hold.
const MAX_UNIX_SECONDS = 8_640_000_000_000;

// Thrown errors are only used as a signal. They never repeat the value that was wrong.
function unreadable(): never {
  throw new Error('Unreadable private network value');
}

function check(condition: boolean): asserts condition {
  if (!condition) {
    unreadable();
  }
}

function required<T>(value: T | undefined): T {
  check(value !== undefined);
  return value;
}

function checkedId(id: string): string {
  check(UUID.test(id));
  return id.toLowerCase();
}

/**
 * Names the exact settings without revealing the peer's public key or the reference to the stored
 * keys, neither of which the user interface needs.
 */
export function policySnapshot(policy: grpcTypes.LocalNetworkAccess): string {
  return createHash('sha256').update(policy.serializeBinary()).digest('hex');
}

export function convertFromLocalNetworkAccess(
  policy?: grpcTypes.LocalNetworkAccess,
): LocalNetworkAccessReading {
  const stored = policy ?? new grpcTypes.LocalNetworkAccess();
  try {
    return {
      snapshot: policySnapshot(stored),
      enabled: stored.getEnabled(),
      rules: stored.getRulesList().map(convertFromLocalRule),
      skipLocalRulesForExcludedApps: stored.hasSkipLocalRulesForExcludedApps()
        ? stored.getSkipLocalRulesForExcludedApps()!
        : true,
      splitDns: convertFromSplitDns(stored.getSplitDns()),
      tunnels: stored.getHomeTunnelsList().map(convertFromTunnel),
      supportsSplitDnsPaths: stored.getSupportsSplitDnsPathModes(),
    };
  } catch {
    return 'unreadable';
  }
}

function convertFromLocalRule(rule: grpcTypes.LocalBypassRule): LocalRule {
  const cidrs = rule.getCidrsList();
  check(cidrs.every((cidr) => parseLocalCidr(cidr).type === 'cidr'));
  return {
    id: checkedId(rule.getId()),
    name: rule.getName(),
    enabled: rule.getEnabled(),
    cidrs,
    wifiNames: rule.getSsidIdsList_asU8().map((bytes) => required(wifiNameFromBytes(bytes))),
  };
}

function convertFromSplitDns(splitDns?: grpcTypes.SplitDnsPolicy): SplitDnsPolicy {
  const converted: SplitDnsPolicy = {
    enabled: splitDns?.getEnabled() ?? false,
    suffixes: splitDns?.getSuffixesList() ?? [],
  };
  if (splitDns?.hasHomeResolver()) {
    converted.resolver = required(normalizeAddress(splitDns.getHomeResolver()!));
  }
  if (splitDns?.hasLocalRuleId()) {
    converted.localRuleId = checkedId(splitDns.getLocalRuleId()!);
  }
  const tunnel = splitDns?.getHomeTunnel();
  if (tunnel) {
    converted.tunnel = tunnel.hasProfileId() ? { id: checkedId(tunnel.getProfileId()!) } : {};
  }
  if (splitDns?.hasPathMode()) {
    converted.path = required(splitDnsPaths.get(splitDns.getPathMode()!));
  }
  return converted;
}

const splitDnsPaths = new Map<grpcTypes.SplitDnsPathMode, SplitDnsPath>([
  [grpcTypes.SplitDnsPathMode.SPLIT_DNS_PATH_MODE_LOCAL, 'local'],
  [grpcTypes.SplitDnsPathMode.SPLIT_DNS_PATH_MODE_TUNNEL, 'tunnel'],
  [grpcTypes.SplitDnsPathMode.SPLIT_DNS_PATH_MODE_AUTOMATIC, 'automatic'],
]);

function convertFromTunnel(tunnel: grpcTypes.HomeTunnel): WireGuardTunnel {
  const prefixes = [
    ...tunnel.getRoutedPrefixesList(),
    ...tunnel.getPeerAllowedIpsList(),
    ...tunnel.getAddressesList(),
  ];
  check(prefixes.every((prefix) => parsePrefix(prefix) !== undefined));
  check(tunnel.getDnsServersList().every((server) => normalizeAddress(server) !== undefined));
  check(tunnel.getPeerPublicKey_asU8().length === PUBLIC_KEY_BYTES);
  const secretRef = checkedId(tunnel.getSecretRef());
  const converted = {
    id: checkedId(tunnel.getId()),
    // The daemon names the keys anew with each import. That name itself stays in this process.
    importId: createHash('sha256').update(secretRef).digest('hex'),
    enabled: tunnel.getEnabled(),
    routeThroughMullvad: tunnel.getRouteThroughMullvad(),
    routedPrefixes: tunnel.getRoutedPrefixesList(),
    conditions: convertFromConditions(tunnel.getConditions()),
    peerAllowedIps: tunnel.getPeerAllowedIpsList(),
    addresses: tunnel.getAddressesList(),
    endpointHost: tunnel.getEndpointHost(),
    endpointPort: tunnel.getEndpointPort(),
    dnsServers: tunnel.getDnsServersList(),
    persistentKeepalive: tunnel.hasPersistentKeepalive()
      ? tunnel.getPersistentKeepalive()
      : undefined,
    mtu: tunnel.hasMtu() ? tunnel.getMtu() : undefined,
    amneziaWg: tunnel.hasAmnezia(),
  };
  check(
    [converted.endpointPort, converted.persistentKeepalive, converted.mtu].every(
      (number) => (number ?? 0) <= MAX_UINT16,
    ),
  );
  return converted;
}

function convertFromConditions(conditions?: grpcTypes.HomeConditions): WireGuardConditions {
  const { Mode } = grpcTypes.HomeConditions;
  const mode = conditions?.getMode() ?? Mode.PAUSE_ON_MATCH;
  check(mode === Mode.PAUSE_ON_MATCH || mode === Mode.CONNECT_ONLY_ON_MATCH);
  const cidrs = conditions?.getCidrsList() ?? [];
  check(cidrs.every((cidr) => normalizeIpv4Cidr(cidr) !== undefined));
  return {
    enabled: conditions?.getEnabled() ?? false,
    mode: mode === Mode.PAUSE_ON_MATCH ? 'pause-on-match' : 'connect-only-on-match',
    wifiNames: (conditions?.getSsidHexList() ?? []).map((name) => required(wifiNameFromHex(name))),
    cidrs,
  };
}

/**
 * The stored settings with the user's changes. Everything the user interface doesn't get to see or
 * change comes from the stored settings, including the public key and the key reference.
 */
export function convertToLocalNetworkAccess(
  stored: grpcTypes.LocalNetworkAccess,
  policy: LocalNetworkAccess,
): grpcTypes.LocalNetworkAccess {
  const storedTunnels = stored.getHomeTunnelsList();
  const changed = new grpcTypes.LocalNetworkAccess();
  changed.setEnabled(policy.enabled);
  changed.setSkipLocalRulesForExcludedApps(policy.skipLocalRulesForExcludedApps);
  changed.setRulesList(policy.rules.map(convertToLocalRule));
  changed.setHomeTunnelsList(
    policy.tunnels.map((tunnel) =>
      convertToTunnel(
        required(storedTunnels.find((stored) => stored.getId().toLowerCase() === tunnel.id)),
        tunnel,
      ),
    ),
  );
  if (!isDefaultSplitDns(policy.splitDns)) {
    changed.setSplitDns(convertToSplitDns(policy.splitDns));
  }
  return changed;
}

function convertToLocalRule(rule: LocalRule): grpcTypes.LocalBypassRule {
  const converted = new grpcTypes.LocalBypassRule();
  converted.setId(rule.id);
  converted.setName(rule.name);
  converted.setEnabled(rule.enabled);
  converted.setCidrsList(rule.cidrs);
  converted.setSsidIdsList(rule.wifiNames.map(wifiNameBytes));
  return converted;
}

function convertToTunnel(
  stored: grpcTypes.HomeTunnel,
  tunnel: WireGuardTunnel,
): grpcTypes.HomeTunnel {
  const converted = grpcTypes.HomeTunnel.deserializeBinary(stored.serializeBinary());
  converted.setEnabled(tunnel.enabled);
  converted.setRouteThroughMullvad(tunnel.routeThroughMullvad);
  converted.setRoutedPrefixesList(tunnel.routedPrefixes);
  converted.setConditions(convertToConditions(tunnel.conditions));
  return converted;
}

function convertToConditions(conditions: WireGuardConditions): grpcTypes.HomeConditions {
  const { Mode } = grpcTypes.HomeConditions;
  const converted = new grpcTypes.HomeConditions();
  converted.setEnabled(conditions.enabled);
  converted.setMode(
    conditions.mode === 'pause-on-match' ? Mode.PAUSE_ON_MATCH : Mode.CONNECT_ONLY_ON_MATCH,
  );
  converted.setSsidHexList(conditions.wifiNames);
  converted.setCidrsList(conditions.cidrs);
  return converted;
}

function isDefaultSplitDns(splitDns: SplitDnsPolicy): boolean {
  return (
    !splitDns.enabled &&
    splitDns.suffixes.length === 0 &&
    splitDns.resolver === undefined &&
    splitDns.localRuleId === undefined &&
    splitDns.tunnel === undefined &&
    splitDns.path === undefined
  );
}

function convertToSplitDns(splitDns: SplitDnsPolicy): grpcTypes.SplitDnsPolicy {
  const converted = new grpcTypes.SplitDnsPolicy();
  converted.setEnabled(splitDns.enabled);
  converted.setSuffixesList(splitDns.suffixes);
  if (splitDns.resolver !== undefined) {
    converted.setHomeResolver(splitDns.resolver);
  }
  if (splitDns.localRuleId !== undefined) {
    converted.setLocalRuleId(splitDns.localRuleId);
  }
  if (splitDns.tunnel !== undefined) {
    const tunnel = new grpcTypes.TunnelDnsAssociation();
    if (splitDns.tunnel.id !== undefined) {
      tunnel.setProfileId(splitDns.tunnel.id);
    }
    converted.setHomeTunnel(tunnel);
  }
  for (const [mode, path] of splitDnsPaths) {
    if (path === splitDns.path) {
      converted.setPathMode(mode);
    }
  }
  return converted;
}

/** Undefined for a status that says nothing usable, which leaves the last one in place. */
export function convertFromWireGuardStatus(
  status: grpcTypes.HomeTunnelStatus,
): WireGuardStatus | undefined {
  try {
    check(status.getRevision() > 0);
    const network = status.getNetwork();
    return {
      revision: status.getRevision(),
      state: convertFromWireGuardState(status),
      problem: wireGuardProblems[status.getProblem()],
      network: network && convertFromCurrentNetwork(network),
    };
  } catch {
    return undefined;
  }
}

function convertFromWireGuardState(status: grpcTypes.HomeTunnelStatus): WireGuardState {
  const { StateCase } = grpcTypes.HomeTunnelStatus;
  switch (status.getStateCase()) {
    case StateCase.INACTIVE:
      return { type: 'inactive' };
    case StateCase.CONNECTING:
      return { type: 'connecting' };
    case StateCase.LAST_HANDSHAKE_UNIX_SECONDS: {
      const seconds = status.getLastHandshakeUnixSeconds();
      check(seconds >= 1 && seconds <= MAX_UNIX_SECONDS);
      return { type: 'connected', lastHandshake: seconds * 1000 };
    }
    case StateCase.ERROR:
      return convertFromWireGuardError(status.getError());
    case StateCase.PAUSED_BY_CONDITION:
      return { type: 'paused', reason: convertFromPause(required(status.getPausedByCondition())) };
    case StateCase.WAITING_FOR_NETWORK:
      return { type: 'waiting-for-network' };
    default:
      return unreadable();
  }
}

function convertFromWireGuardError(error: grpcTypes.HomeTunnelStatus.Error): WireGuardState {
  switch (error) {
    case grpcTypes.HomeTunnelStatus.Error.CREDENTIALS_UNAVAILABLE:
      return { type: 'keys-unavailable' };
    case grpcTypes.HomeTunnelStatus.Error.CARRIER_FAILED:
      return { type: 'failed' };
    case grpcTypes.HomeTunnelStatus.Error.WAITING_FOR_MULLVAD:
      return { type: 'waiting-for-mullvad' };
    default:
      return unreadable();
  }
}

function convertFromPause(pause: grpcTypes.HomeConditionPause): PauseReason {
  const { ReasonCase } = grpcTypes.HomeConditionPause;
  switch (pause.getReasonCase()) {
    case ReasonCase.MATCHING_SSID_HEX:
      return { type: 'wifi', wifiName: required(wifiNameFromHex(pause.getMatchingSsidHex())) };
    case ReasonCase.MATCHING_CIDR: {
      const cidr = pause.getMatchingCidr();
      check(normalizeIpv4Cidr(cidr) === cidr);
      return { type: 'range', cidr };
    }
    case ReasonCase.MATCHING_GROUP:
      return convertFromGroup(required(pause.getMatchingGroup()));
    case ReasonCase.NO_MATCH:
      return { type: 'no-match' };
    case ReasonCase.UNKNOWN:
      return { type: 'unknown' };
    default:
      return unreadable();
  }
}

/** This app has no groups, so it names the part that says most. */
function convertFromGroup(group: grpcTypes.HomeConditionGroup): PauseReason {
  const [name, cidr] = [group.getSsidHex(), group.getCidr()];
  check(!cidr || normalizeIpv4Cidr(cidr) === cidr);
  if (name) {
    return { type: 'wifi', wifiName: required(wifiNameFromHex(name)) };
  }
  return cidr ? { type: 'range', cidr } : { type: 'this-kind' };
}

function convertFromCurrentNetwork(network: grpcTypes.HomeConditionNetwork): CurrentNetwork {
  const { Transport } = grpcTypes.HomeConditionNetwork;
  const transports = {
    [Transport.WIFI]: 'wifi',
    [Transport.ETHERNET]: 'ethernet',
    [Transport.CELLULAR]: 'cellular',
    [Transport.OTHER]: 'other',
  } as const;
  const addresses = network.getAddressesList();
  check(addresses.every((address) => normalizeIpv4Cidr(address) !== undefined));
  return {
    transport: transports[network.getTransport()] ?? 'other',
    wifiName: network.hasSsidHex() ? required(wifiNameFromHex(network.getSsidHex()!)) : undefined,
    addresses,
  };
}

export function convertFromLocalNetworkStatus(
  status: grpcTypes.LocalNetworkStatus,
): LocalNetworkStatus {
  try {
    return {
      revision: status.getRevision(),
      observerAvailable: status.getObserverAvailable(),
      forwarding: required(localForwarding[status.getForwarding()]),
      connectedWifi: convertFromConnectedWifi(required(status.getCurrentWifi())),
      rules: status.getRulesList().map((rule) => ({
        id: checkedId(rule.getId()),
        state: convertFromLocalRuleState(rule),
      })),
      unprotected: status.hasUnprotected()
        ? // Another reason is no less serious.
          (unprotectedReasons[status.getUnprotected()!] ?? 'interrupted')
        : undefined,
      splitDns: splitDnsStates[status.getSplitDns()],
      localGuard: localGuards[status.getLocalGuard()],
      blockedDns: status.getBlockedDnsList().map(convertFromBlockedDnsServer),
    };
  } catch {
    // The revision still counts, so that an older status can't replace this one.
    return unreadableLocalNetworkStatus(status.getRevision());
  }
}

/** The command line also shows which server it is. */
function convertFromBlockedDnsServer(server: grpcTypes.BlockedDnsServer): BlockedDnsReason {
  const { Reason } = grpcTypes.BlockedDnsServer;
  switch (server.getReason()) {
    case Reason.SAME_DOMAIN:
      return { type: 'same-domain', domain: server.getDomain() };
    case Reason.ONE_LABEL:
      return { type: 'one-label', entry: server.getDomain() };
    case Reason.EARLIER_LOOKUPS:
      return { type: 'earlier-lookups' };
    default:
      throw new Error('Unknown reason for a blocked DNS server');
  }
}

function unreadableLocalNetworkStatus(revision: number): LocalNetworkStatus {
  return {
    revision,
    observerAvailable: false,
    forwarding: 'unknown',
    connectedWifi: { type: 'unknown', reason: 'pending' },
    rules: [],
  };
}

// Lists in the order of the numbers in management_interface.proto.
// A problem that only a newer daemon knows is none.
const wireGuardProblems: Array<WireGuardProblem | undefined> = [
  undefined,
  'keys-unreadable',
  'server-not-found',
  'no-network',
  'no-answer',
  'system-refused',
  'configuration-unusable',
  'mullvad-not-connected',
];
const settingFaults: Array<SettingFault | undefined> = ['wrong', 'missing', 'twice'];
const localForwarding: Array<LocalForwarding | undefined> = [
  'not-available',
  'off',
  'active',
  'paused',
  'failed',
];
const unprotectedReasons: Array<UnprotectedReason | undefined> = [
  'interrupted',
  'other-vpn',
  'vpn-permission-missing',
];
const splitDnsStates: Array<SplitDnsState | undefined> = [
  undefined,
  'off',
  'changing',
  'active',
  'port-in-use',
  'failed',
];
const localGuards: Array<LocalGuard | undefined> = [
  undefined,
  'closed',
  'system',
  'best-effort',
  'several-cables',
];
const wifiUnknownReasons: Array<WifiUnknownReason | undefined> = [
  'permission-missing',
  'location-off',
  'not-on-wifi',
  'multiple-wifi',
  'pending',
];
const localRuleInactiveReasons: Array<LocalRuleInactiveReason | undefined> = [
  'policy-off',
  'rule-off',
  'local-permission-missing',
  'location-permission-missing',
  'background-location-missing',
  'location-off',
  'no-eligible-network',
  'waiting-for-network-details',
  'different-wifi',
  'wifi-name-unknown',
  'multiple-networks',
  'observer-unavailable',
];

function convertFromConnectedWifi(wifi: grpcTypes.ConnectedWifi): ConnectedWifi {
  const { IdentityCase } = grpcTypes.ConnectedWifi;
  switch (wifi.getIdentityCase()) {
    case IdentityCase.SSID:
      return { type: 'known', wifiName: required(wifiNameFromBytes(wifi.getSsid_asU8())) };
    case IdentityCase.UNKNOWN:
      return { type: 'unknown', reason: required(wifiUnknownReasons[wifi.getUnknown()]) };
    default:
      return unreadable();
  }
}

function convertFromLocalRuleState(rule: grpcTypes.LocalRuleStatus): LocalRuleState {
  const { State } = grpcTypes.LocalRuleStatus;
  switch (rule.getState()) {
    case State.CONDITIONS_MET:
      check(!rule.hasReason());
      return { type: 'conditions-met' };
    case State.FORWARDING:
      check(!rule.hasReason());
      return { type: 'forwarding' };
    case State.INACTIVE:
      check(rule.hasReason());
      return { type: 'inactive', reason: required(localRuleInactiveReasons[rule.getReason()!]) };
    default:
      return unreadable();
  }
}

export function convertToImportConfiguration(utf8: Uint8Array): grpcTypes.HomeImportRequest {
  const configuration = new grpcTypes.HomeImportConfiguration();
  configuration.setUtf8(utf8);
  const request = new grpcTypes.HomeImportRequest();
  request.setConfiguration(configuration);
  return request;
}

export function convertToManualImport(input: ManualTunnelInput): grpcTypes.HomeImportRequest {
  const manual = new grpcTypes.HomeImportManual();
  manual.setPrivateKey(input.privateKey);
  manual.setAddresses(input.addresses);
  manual.setDns(input.dns);
  manual.setMtu(input.mtu);
  manual.setPublicKey(input.publicKey);
  manual.setPresharedKey(input.presharedKey);
  manual.setAllowedIps(input.allowedIps);
  manual.setEndpoint(input.endpoint);
  manual.setKeepalive(input.keepalive);
  const request = new grpcTypes.HomeImportRequest();
  request.setManual(manual);
  return request;
}

export function convertToImportDraft(draftId: string): grpcTypes.HomeImportDraft {
  const draft = new grpcTypes.HomeImportDraft();
  draft.setId(draftId);
  return draft;
}

export function convertToImportConfirmation(
  confirmation: ImportConfirmation,
): grpcTypes.HomeImportConfirm {
  const converted = new grpcTypes.HomeImportConfirm();
  converted.setDraft(convertToImportDraft(confirmation.draftId));
  if (confirmation.routedPrefixes !== undefined) {
    const routes = new grpcTypes.HomeImportRoutes();
    routes.setPrefixesList(confirmation.routedPrefixes);
    converted.setRoutes(routes);
  }
  if (confirmation.splitDns !== undefined) {
    converted.setSplitDns(convertToSplitDns(confirmation.splitDns));
  }
  return converted;
}

class ImportRefusedError extends Error {
  public constructor(public readonly reason: ImportError) {
    super('Import refused');
  }
}

/** Throws the reason if the daemon refused. `convertToImportError` reads it. */
export function convertFromImportResult(result: grpcTypes.HomeImportResult): ImportPreview {
  const refusal = result.getRefusal();
  if (refusal) {
    throw new ImportRefusedError(convertFromImportRefusal(refusal));
  }
  return convertFromImportPreview(required(result.getDraft()));
}

function convertFromImportRefusal(refusal: grpcTypes.HomeImportRefusal): ImportError {
  const { Reason } = grpcTypes.HomeImportRefusal;
  switch (refusal.getReason()) {
    case Reason.TOO_LARGE:
      return 'input-too-large';
    case Reason.DAMAGED:
      return 'link-damaged';
    case Reason.NEWER_FORMAT:
      return 'link-too-new';
    case Reason.SUBSCRIPTION:
      return 'subscription-link';
    case Reason.ADMIN_LINK:
      return 'admin-link';
    case Reason.OTHER_PROTOCOL:
      return 'unsupported-protocol';
    case Reason.AMBIGUOUS:
      return 'several-connections';
    case Reason.INCOMPLETE:
      return 'no-client-configuration';
    case Reason.INVALID_FIELD:
      return refusal.getField()
        ? {
            type: 'invalid-setting',
            name: refusal.getField(),
            fault: settingFaults[refusal.getFault()] ?? 'wrong',
          }
        : 'invalid-input';
    default:
      return 'invalid-input';
  }
}

export function convertFromImportPreview(preview: grpcTypes.HomeImportPreview): ImportPreview {
  return {
    draftId: required(preview.getDraft()).getId(),
    routedPrefixes: preview.getRoutedPrefixesList(),
    peerAllowedIps: preview.getPeerAllowedIpsList(),
    addresses: preview.getAddressesList(),
    endpointHost: preview.getEndpointHost(),
    endpointPort: preview.getEndpointPort(),
    persistentKeepalive: preview.hasPersistentKeepalive()
      ? preview.getPersistentKeepalive()
      : undefined,
    mtu: preview.hasMtu() ? preview.getMtu() : undefined,
    dnsServers: preview.getDnsServersList(),
    dnsSearch: preview.getDnsSearchList(),
    amneziaWg: preview.getAmneziaWg(),
    ignored: preview.getIgnoredList().map((ignored) => ({
      section: ignored.getSection(),
      key: ignored.getKey(),
      line: ignored.getLine(),
    })),
  };
}

const toolRouteKinds: Array<ToolRouteKind | undefined> = [
  'unknown',
  'wireguard',
  'local',
  'mullvad',
  'direct',
  'blocked',
  'mullvad-dns',
  'system-dns',
];
const toolBlockReasons: Array<ToolBlockReason | undefined> = [
  'unspecified',
  'kill-switch',
  'waiting-for-mullvad',
  'wireguard-off',
  'wireguard-unavailable',
  'local-icmp-unsupported',
  'mullvad-connecting',
  'mullvad-blocked',
  'split-dns-unavailable',
  'private-dns',
  'not-in-allowed-ips',
];
const dnsCheckOutcomes: Array<DnsCheckAnswer['outcome'] | undefined> = [
  'unavailable',
  'response',
  'timeout',
  'blocked',
];

export function convertFromToolRoute(route?: grpcTypes.ToolRouteInfo): ToolRoute {
  return {
    kind: toolRouteKinds[route?.getKind() ?? 0] ?? 'unknown',
    blockReason: toolBlockReasons[route?.getBlockReason() ?? 0] ?? 'unspecified',
    range: route?.hasRange() ? route.getRange() : undefined,
    rule: route?.hasRule() ? route.getRule() : undefined,
    suffix: route?.hasSuffix() ? route.getSuffix() : undefined,
    relay: route?.hasRelay() ? route.getRelay() : undefined,
    interfaceName: route?.hasInterfaceName() ? route.getInterfaceName() : undefined,
    wifiName: route?.hasWifiName() ? route.getWifiName() : undefined,
    transport: route?.hasTransport() ? route.getTransport() : undefined,
    captureEpoch: route?.getCaptureEpoch() ?? 0,
    networkHandle: route?.getNetworkHandle() ?? 0,
  };
}

export function convertFromDnsCheckAnswer(answer: grpcTypes.DnsCheckAnswer): DnsCheckAnswer {
  const outcome = dnsCheckOutcomes[answer.getOutcome()] ?? 'unavailable';
  return {
    ipv6: answer.getIpv6(),
    outcome,
    responseCode: answer.hasResponseCode() ? answer.getResponseCode() : undefined,
    addresses: answer.getAddressesList(),
    latencyMs: answer.getLatencyMs(),
    // Nothing was asked, so no server may be shown as having been used.
    server: answer.hasServer() && outcome !== 'blocked' ? answer.getServer() : undefined,
    route: convertFromToolRoute(answer.getRoute()),
  };
}

// Daemon messages can describe what was sent, so only the status code is used and only these words
// ever leave this file.

function statusCode(error: unknown): grpc.status | undefined {
  return (error as Partial<grpc.ServiceError> | undefined)?.code;
}

// The words in `mullvad-management-interface/src/lib.rs`.
const saveProblems: Partial<Record<string, SaveProblem>> = {
  not_saved_disk_full: 'disk-full',
  not_saved_disk_not_writable: 'disk-not-writable',
  range_used_twice: 'range-used-twice',
};

/** The reason that the daemon has put beside the code. */
function saveProblem(error: unknown): SaveProblem | undefined {
  const metadata = (error as Partial<grpc.ServiceError> | undefined)?.metadata;
  const details = metadata?.get('grpc-status-details-bin')[0];
  return details === undefined ? undefined : saveProblems[details.toString()];
}

export function convertToPolicyChangeError(error: unknown): PolicyChangeError {
  const problem = saveProblem(error);
  if (problem) {
    return problem;
  }
  switch (statusCode(error)) {
    case grpc.status.ABORTED:
      return 'conflict';
    case grpc.status.INVALID_ARGUMENT:
      return 'invalid';
    case grpc.status.UNIMPLEMENTED:
      return 'unsupported';
    default:
      return 'failed';
  }
}

export function convertToDeleteTunnelError(error: unknown): DeleteTunnelError {
  const problem = saveProblem(error);
  if (problem) {
    return problem;
  }
  switch (statusCode(error)) {
    case grpc.status.ABORTED:
      return 'conflict';
    case grpc.status.FAILED_PRECONDITION:
      return 'in-use-by-split-dns';
    case grpc.status.UNIMPLEMENTED:
      return 'unsupported';
    default:
      return 'failed';
  }
}

export function convertToImportError(error: unknown): ImportError {
  if (error instanceof ImportRefusedError) {
    return error.reason;
  }
  const problem = saveProblem(error);
  if (problem) {
    return problem;
  }
  switch (statusCode(error)) {
    case grpc.status.INVALID_ARGUMENT:
      return 'invalid-input';
    case grpc.status.FAILED_PRECONDITION:
      return 'preview-expired';
    case grpc.status.ABORTED:
      return 'policy-changed';
    case grpc.status.UNIMPLEMENTED:
      return 'unsupported';
    case grpc.status.UNAVAILABLE:
    case grpc.status.DEADLINE_EXCEEDED:
      return 'unavailable';
    default:
      return 'unexpected';
  }
}

export function convertToToolError(error: unknown): ToolError {
  return statusCode(error) === grpc.status.UNIMPLEMENTED ? 'unsupported' : 'failed';
}

/** What a refused empty request says about whether the daemon knows the call. */
export function convertToSupport(error: unknown): Support {
  switch (statusCode(error)) {
    case grpc.status.UNIMPLEMENTED:
      return 'unsupported';
    case grpc.status.INVALID_ARGUMENT:
      return 'supported';
    default:
      return 'unknown';
  }
}
