// Krtek's WireGuard tunnel, local network rules, split DNS and tools, as the
// user interface sees them. No type in here can hold a WireGuard key, except
// `ManualTunnelInput`, which only travels from the form to the daemon.

/** Exact Wi-Fi name bytes as lowercase hex. Use `wifiNameText` to show one. */
export type WifiName = string;

export interface LocalRule {
  id: string;
  name: string;
  enabled: boolean;
  cidrs: string[];
  /** Empty means any network. */
  wifiNames: WifiName[];
}

export type SplitDnsPath = 'local' | 'tunnel' | 'automatic';

export interface SplitDnsPolicy {
  enabled: boolean;
  suffixes: string[];
  resolver?: string;
  localRuleId?: string;
  /** Present without an ID when the tunnel path is chosen but no tunnel is. */
  tunnel?: { id?: string };
  /** Missing in old settings, where the associations decide the path. */
  path?: SplitDnsPath;
}

export type ConditionMode = 'pause-on-match' | 'connect-only-on-match';

export interface WireGuardConditions {
  enabled: boolean;
  mode: ConditionMode;
  wifiNames: WifiName[];
  cidrs: string[];
}

export interface WireGuardTunnel {
  id: string;
  /** Another import gives another one, although the tunnel keeps its ID. */
  readonly importId: string;
  enabled: boolean;
  routeThroughMullvad: boolean;
  routedPrefixes: string[];
  conditions: WireGuardConditions;
  // The daemon owns the rest. Changes to these are ignored when saving.
  readonly peerAllowedIps: string[];
  readonly addresses: string[];
  readonly endpointHost: string;
  readonly endpointPort: number;
  readonly dnsServers: string[];
  readonly persistentKeepalive?: number;
  readonly mtu?: number;
  /** AmneziaWG instead of plain WireGuard. Its settings stay in the main process. */
  readonly amneziaWg: boolean;
}

export interface LocalNetworkAccess {
  /**
   * Names the exact stored settings this copy was read from. Saving is refused
   * as a conflict when the stored settings are no longer the same.
   */
  readonly snapshot: string;
  enabled: boolean;
  rules: LocalRule[];
  skipLocalRulesForExcludedApps: boolean;
  splitDns: SplitDnsPolicy;
  /** At most one today. */
  tunnels: WireGuardTunnel[];
  readonly supportsSplitDnsPaths: boolean;
}

/** Stored settings that this app can't represent are never shown as "off". */
export type LocalNetworkAccessReading = LocalNetworkAccess | 'unreadable';

export type NetworkTransport = 'wifi' | 'ethernet' | 'cellular' | 'other';

export interface CurrentNetwork {
  transport: NetworkTransport;
  wifiName?: WifiName;
  /** Assigned addresses with their prefix length. */
  addresses: string[];
}

export type PauseReason =
  | { type: 'wifi'; wifiName: WifiName }
  | { type: 'range'; cidr: string }
  /** Any Wi-Fi network, or Ethernet. */
  | { type: 'this-kind' }
  | { type: 'no-match' }
  | { type: 'unknown' };

export type WireGuardState =
  | { type: 'inactive' }
  | { type: 'connecting' }
  | { type: 'connected'; lastHandshake: number }
  | { type: 'keys-unavailable' }
  | { type: 'failed' }
  | { type: 'waiting-for-mullvad' }
  | { type: 'waiting-for-network' }
  | { type: 'paused'; reason: PauseReason };

/** Why the tunnel doesn't connect, while the daemon keeps trying. */
export type WireGuardProblem =
  | 'keys-unreadable'
  | 'server-not-found'
  | 'no-network'
  | 'no-answer'
  | 'system-refused'
  | 'configuration-unusable'
  | 'mullvad-not-connected';

export interface WireGuardStatus {
  revision: number;
  state: WireGuardState;
  problem?: WireGuardProblem;
  network?: CurrentNetwork;
}

/** 'unknown' if the app can't read what the daemon says. */
export type LocalForwarding = 'unknown' | 'not-available' | 'off' | 'active' | 'paused' | 'failed';

export type WifiUnknownReason =
  | 'permission-missing'
  | 'location-off'
  | 'not-on-wifi'
  | 'multiple-wifi'
  | 'pending';

export type ConnectedWifi =
  | { type: 'known'; wifiName: WifiName }
  | { type: 'unknown'; reason: WifiUnknownReason };

export type LocalRuleInactiveReason =
  | 'policy-off'
  | 'rule-off'
  | 'local-permission-missing'
  | 'location-permission-missing'
  | 'background-location-missing'
  | 'location-off'
  | 'no-eligible-network'
  | 'waiting-for-network-details'
  | 'different-wifi'
  | 'wifi-name-unknown'
  | 'multiple-networks'
  | 'observer-unavailable';

export type LocalRuleState =
  | { type: 'conditions-met' }
  | { type: 'forwarding' }
  | { type: 'inactive'; reason: LocalRuleInactiveReason };

/** Why ranges that should be held are not. Computers only have the first one. */
export type UnprotectedReason = 'interrupted' | 'other-vpn' | 'vpn-permission-missing';

export type SplitDnsState = 'off' | 'changing' | 'active' | 'port-in-use' | 'failed';

/** Why systemd-resolved may not ask a DNS server. It would get names on the list there. */
export type BlockedDnsReason =
  | { type: 'same-domain'; domain: string }
  | { type: 'one-label'; entry: string }
  | { type: 'earlier-lookups' };

/** What closes the local networks when this computer moves to another one. */
export type LocalGuard = 'closed' | 'system' | 'best-effort' | 'several-cables';

export interface LocalNetworkStatus {
  revision: number;
  observerAvailable: boolean;
  forwarding: LocalForwarding;
  connectedWifi: ConnectedWifi;
  rules: Array<{ id: string; state: LocalRuleState }>;
  /** Concerns the ranges of the WireGuard tunnel too, also while it is off. */
  unprotected?: UnprotectedReason;
  /** Missing if the daemon does not report it, as the next one. */
  splitDns?: SplitDnsState;
  localGuard?: LocalGuard;
  /** One for each blocked server. Only on Linux. */
  blockedDns?: BlockedDnsReason[];
}

/** `unknown` until the daemon has answered. */
export type Support = 'supported' | 'unsupported' | 'unknown';

export interface PrivateNetworkSupport {
  importTunnel: Support;
  deleteTunnel: Support;
  ping: Support;
  dnsCheck: Support;
}

/** What the daemon observes, as opposed to what the user has configured. */
export interface PrivateNetworkState {
  wireGuardStatus?: WireGuardStatus;
  localNetworkStatus?: LocalNetworkStatus;
  support: PrivateNetworkSupport;
}

export type Result<T, E> = { type: 'success'; value: T } | { type: 'error'; error: E };

export interface SentOver {
  /** Names the connection to the daemon, to see later whether it is still the same one. */
  connection?: number;
}

/** Why the daemon could not save anything. The settings from before still apply. */
export type SaveProblem = 'disk-full' | 'disk-not-writable' | 'range-used-twice';

/** With `failed`, nobody knows whether the change was saved. */
export type PolicyChangeError = 'conflict' | 'invalid' | 'unsupported' | 'failed' | SaveProblem;
export type PolicyChangeResult = Result<void, PolicyChangeError> & SentOver;

export type DeleteTunnelError =
  | 'conflict'
  | 'in-use-by-split-dns'
  | 'unsupported'
  | 'failed'
  | SaveProblem;
export type DeleteTunnelResult = Result<void, DeleteTunnelError> & SentOver;

/** The settings as the daemon has them now, read to go on with a change that was not saved. */
export interface NewestPolicy {
  /** Missing if the daemon stayed away. */
  policy?: LocalNetworkAccessReading;
  /** The daemon was away since the change was sent and came back, so it may have been lost. */
  reconnected: boolean;
}

/** How long a change waits for a daemon that went away. */
export const daemonReturnTimeout = 10_000;

/** The form in "Enter manually". Never store, log or put this in a route. */
export interface ManualTunnelInput {
  privateKey: string;
  addresses: string;
  dns: string;
  mtu: string;
  publicKey: string;
  presharedKey: string;
  allowedIps: string;
  endpoint: string;
  keepalive: string;
}

export type ImportSource =
  | { type: 'text'; text: string }
  | { type: 'file'; path: string }
  | { type: 'manual'; input: ManualTunnelInput };

/** What the daemon read from an import. It holds no keys. */
export interface ImportPreview {
  draftId: string;
  routedPrefixes: string[];
  peerAllowedIps: string[];
  addresses: string[];
  endpointHost: string;
  endpointPort: number;
  persistentKeepalive?: number;
  mtu?: number;
  dnsServers: string[];
  dnsSearch: string[];
  amneziaWg: boolean;
  ignored: Array<{ section: string; key: string; line: number }>;
}

export interface ImportConfirmation {
  draftId: string;
  /** Missing accepts the previewed ranges; an empty list means no ranges. */
  routedPrefixes?: string[];
  splitDns?: SplitDnsPolicy;
}

export type SettingFault = 'wrong' | 'missing' | 'twice';

export type ImportError =
  | 'invalid-input'
  | 'input-too-large'
  | 'link-damaged'
  | 'link-too-new'
  | 'subscription-link'
  | 'admin-link'
  | 'unsupported-protocol'
  | 'several-connections'
  | 'no-client-configuration'
  /** `name` is a fixed name of the daemon, never something from the configuration. */
  | { type: 'invalid-setting'; name: string; fault: SettingFault }
  | 'file-unreadable'
  | 'no-qr-code'
  | 'picture-too-large'
  | SaveProblem
  | 'preview-expired'
  | 'policy-changed'
  | 'unsupported'
  | 'unavailable'
  | 'unexpected';
export type ImportPreviewResult = Result<ImportPreview, ImportError>;
export type ImportConfirmResult = Result<void, ImportError>;

export type ToolRouteKind =
  | 'unknown'
  | 'wireguard'
  | 'local'
  | 'mullvad'
  | 'direct'
  | 'blocked'
  | 'mullvad-dns'
  | 'system-dns';

export type ToolBlockReason =
  | 'unspecified'
  | 'kill-switch'
  | 'waiting-for-mullvad'
  | 'wireguard-off'
  | 'wireguard-unavailable'
  | 'local-icmp-unsupported'
  | 'mullvad-connecting'
  | 'mullvad-blocked'
  | 'split-dns-unavailable'
  | 'private-dns'
  | 'not-in-allowed-ips';

export interface ToolRoute {
  kind: ToolRouteKind;
  blockReason: ToolBlockReason;
  range?: string;
  rule?: string;
  suffix?: string;
  relay?: string;
  interfaceName?: string;
  wifiName?: string;
  transport?: string;
  captureEpoch: number;
  networkHandle: number;
}

export interface DnsCheckAnswer {
  ipv6: boolean;
  outcome: 'unavailable' | 'response' | 'timeout' | 'blocked';
  responseCode?: number;
  addresses: string[];
  latencyMs: number;
  server?: string;
  route: ToolRoute;
}

export type ToolError = 'unsupported' | 'failed';
export type ToolRouteResult = Result<ToolRoute, ToolError>;
export type DnsCheckResult = Result<DnsCheckAnswer[], ToolError>;

export interface PingProbe {
  outcome: 'reply' | 'timeout' | 'unreachable';
  /** Whether a packet is known to have left. */
  sent: boolean;
  latencyMs?: number;
}

export const unknownSupport: PrivateNetworkSupport = {
  importTunnel: 'unknown',
  deleteTunnel: 'unknown',
  ping: 'unknown',
  dnsCheck: 'unknown',
};

export const maxImportBytes = 64 * 1024;
