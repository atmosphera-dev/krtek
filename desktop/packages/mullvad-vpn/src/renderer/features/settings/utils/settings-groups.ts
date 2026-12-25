import { MultihopMode } from '../../../../shared/daemon-rpc-types';
import { RoutePath } from '../../../../shared/routes';

export type SettingsRowId =
  | 'mullvad-settings'
  | 'daita'
  | 'multihop'
  | 'api-access'
  | 'wireguard-settings'
  | 'split-dns'
  | 'split-tunneling'
  | 'local-network-sharing'
  | 'auto-connect'
  | 'ping'
  | 'dns-check'
  | 'user-interface-settings'
  | 'app-info'
  | 'developer-tools'
  | 'report-a-problem'
  | 'faqs-and-guides'
  | 'privacy-policy';

export type SettingsGroupId =
  | 'mullvad'
  | 'wireguard'
  | 'vpn'
  | 'tools'
  | 'application'
  | 'support';

export type SettingsValue = 'on' | 'off' | 'needs-attention' | MultihopMode;

export type SettingsTarget =
  | { type: 'page'; route: RoutePath }
  | { type: 'link'; url: 'newIssue' | 'faq' };

export interface SettingsRow {
  id: SettingsRowId;
  target: SettingsTarget;
  value?: SettingsValue;
  /** Dimmed. A row that can't be used is never removed, because the list would jump. */
  disabled: boolean;
}

export interface SettingsGroup {
  id: SettingsGroupId;
  rows: SettingsRow[];
}

export interface SettingsState {
  /** Logged in to Mullvad, with a daemon to talk to. */
  hasAccount: boolean;
  splitTunnelingSupported: boolean;
  daita: boolean;
  multihop: MultihopMode;
  /** Undefined without a tunnel. */
  wireGuard?: boolean;
  splitDns?: boolean | 'needs-attention';
  localNetworkSharing: boolean;
  development: boolean;
}

/** Android's `settingsGroups`, with every row always there. */
export function getSettingsGroups(state: SettingsState): SettingsGroup[] {
  const needsAccount = { disabled: !state.hasAccount };

  return [
    {
      id: 'mullvad',
      rows: [
        page('mullvad-settings', RoutePath.vpnSettings, needsAccount),
        page('daita', RoutePath.daitaSettings, { ...needsAccount, value: onOrOff(state.daita) }),
        page('multihop', RoutePath.multihopSettings, { ...needsAccount, value: state.multihop }),
        page('api-access', RoutePath.apiAccessMethods),
      ],
    },
    {
      id: 'wireguard',
      rows: [
        page('wireguard-settings', RoutePath.wireGuardSettings, {
          value: onOrOff(state.wireGuard),
        }),
        page('split-dns', RoutePath.splitDns, {
          value: state.splitDns === 'needs-attention' ? state.splitDns : onOrOff(state.splitDns),
        }),
      ],
    },
    {
      id: 'vpn',
      rows: [
        page('split-tunneling', RoutePath.splitTunneling, {
          disabled: !state.hasAccount || !state.splitTunnelingSupported,
        }),
        page('local-network-sharing', RoutePath.localNetworkSharing, {
          value: onOrOff(state.localNetworkSharing),
        }),
        page('auto-connect', RoutePath.autoConnect),
      ],
    },
    {
      id: 'tools',
      rows: [page('ping', RoutePath.ping), page('dns-check', RoutePath.dnsCheck)],
    },
    {
      id: 'application',
      rows: [
        page('user-interface-settings', RoutePath.userInterfaceSettings),
        page('app-info', RoutePath.appInfo),
        ...(state.development ? [page('developer-tools', RoutePath.debug)] : []),
      ],
    },
    {
      id: 'support',
      rows: [
        link('report-a-problem', 'newIssue'),
        link('faqs-and-guides', 'faq'),
        page('privacy-policy', RoutePath.privacyPolicy),
      ],
    },
  ];
}

function page(
  id: SettingsRowId,
  route: RoutePath,
  options?: Partial<Pick<SettingsRow, 'value' | 'disabled'>>,
): SettingsRow {
  return { id, target: { type: 'page', route }, disabled: false, ...options };
}

function link(id: SettingsRowId, url: 'newIssue' | 'faq'): SettingsRow {
  return { id, target: { type: 'link', url }, disabled: false };
}

function onOrOff(value?: boolean): SettingsValue | undefined {
  return value === undefined ? undefined : value ? 'on' : 'off';
}
