import { strings } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { MaterialIconName } from '../../../lib/krtek';
import { SettingsGroupId, SettingsRowId, SettingsValue } from './settings-groups';

export const settingsIcons: Record<SettingsRowId, MaterialIconName> = {
  'mullvad-settings': 'tune',
  daita: 'shield',
  multihop: 'fork-right',
  'api-access': 'code',
  'wireguard-settings': 'vpn-key',
  'split-dns': 'storage',
  'split-tunneling': 'fork-right',
  'local-network-sharing': 'account-tree',
  'auto-connect': 'power-settings-new',
  ping: 'radar',
  'dns-check': 'dns',
  'user-interface-settings': 'settings',
  'app-info': 'info',
  'developer-tools': 'code',
  'report-a-problem': 'bug-report',
  'faqs-and-guides': 'help',
  'privacy-policy': 'lock',
};

export function getSettingsTitle(id: SettingsRowId): string {
  switch (id) {
    case 'mullvad-settings':
      // TRANSLATORS: Opens the settings of the connection to Mullvad.
      return messages.pgettext('settings-view', 'Mullvad settings');
    case 'daita':
      return strings.daita;
    case 'multihop':
      return messages.pgettext('settings-view', 'Multihop');
    case 'api-access':
      // TRANSLATORS: Navigation button to the 'API access methods' view
      return messages.pgettext('settings-view', 'API access');
    case 'wireguard-settings':
      // TRANSLATORS: Opens the settings of the user's own WireGuard tunnel.
      return messages.pgettext('settings-view', 'WireGuard settings');
    case 'split-dns':
      return messages.pgettext('settings-view', 'Split DNS');
    case 'split-tunneling':
      return strings.splitTunneling;
    case 'local-network-sharing':
      return messages.pgettext('vpn-settings-view', 'Local network sharing');
    case 'auto-connect':
      return messages.gettext('Auto-connect & Lockdown mode');
    case 'ping':
      return messages.pgettext('tools-feature', 'Ping');
    case 'dns-check':
      return messages.pgettext('tools-feature', 'DNS check');
    case 'user-interface-settings':
      // TRANSLATORS: Navigation button to the 'User interface settings' view
      return messages.pgettext('settings-view', 'User interface settings');
    case 'app-info':
      // TRANSLATORS: Navigation button to the 'App info' view
      return messages.pgettext('settings-view', 'App info');
    case 'developer-tools':
      return 'Developer tools';
    case 'report-a-problem':
      return messages.pgettext('support-view', 'Report a problem');
    case 'faqs-and-guides':
      return messages.pgettext('support-view', 'FAQs & Guides');
    case 'privacy-policy':
      return messages.gettext('Privacy policy');
  }
}

/** The last group has no heading. */
export function getSettingsHeading(id: SettingsGroupId): string | undefined {
  switch (id) {
    case 'mullvad':
      return 'Mullvad';
    case 'wireguard':
      return strings.wireguard;
    case 'vpn':
      // TRANSLATORS: Heading of the settings that are about both Mullvad and WireGuard.
      return messages.pgettext('settings-view', 'VPN');
    case 'tools':
      // TRANSLATORS: Heading of the ping and DNS check rows.
      return messages.pgettext('settings-view', 'Tools');
    case 'application':
      // TRANSLATORS: Heading of the settings that are about the app itself.
      return messages.pgettext('settings-view', 'Application');
    case 'support':
      return undefined;
  }
}

export function getSettingsValueText(value: SettingsValue): string {
  switch (value) {
    case 'on':
      return messages.gettext('On');
    case 'off':
      return messages.gettext('Off');
    case 'needs-attention':
      return messages.pgettext('split-dns-feature', 'Needs attention');
    case 'always':
      // TRANSLATORS: Display name of the currently selected option for the Multihop mode setting
      // TRANSLATORS: when the "Always" option is selected.
      return messages.pgettext('settings-view', 'Always');
    case 'never':
      // TRANSLATORS: Display name of the currently selected option for the Multihop mode setting
      // TRANSLATORS: when the "Never" option is selected.
      return messages.pgettext('settings-view', 'Never');
    case 'when-needed':
      // TRANSLATORS: Display name of the currently selected option for the Multihop mode setting
      // TRANSLATORS: when the "When needed" option is selected.
      return messages.pgettext('settings-view', 'When needed');
  }
}
