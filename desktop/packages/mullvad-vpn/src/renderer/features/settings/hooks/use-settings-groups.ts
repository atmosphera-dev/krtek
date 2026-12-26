import {
  useAccountStatus,
  useSettingsDaitaEnabled,
  useSettingsRelaySettings,
  useUserInterfaceConnectedToDaemon,
  useUserInterfaceIsMacOs13OrNewer,
} from '../../../redux/hooks';
import { useAllowLan } from '../../lan-sharing/hooks';
import { useMultihop } from '../../multihop/hooks';
import { useLocalNetworkAccess } from '../../private-networks/hooks';
import { tunnelOf } from '../../private-networks/utils/policy';
import { getSettingsGroups, SettingsGroup, SettingsState } from '../utils';

export function useSettingsGroups(): SettingsGroup[] {
  const { status } = useAccountStatus();
  const { connectedToDaemon } = useUserInterfaceConnectedToDaemon();
  const { isMacOs13OrNewer } = useUserInterfaceIsMacOs13OrNewer();
  const { daitaEnabled } = useSettingsDaitaEnabled();
  const { relaySettings } = useSettingsRelaySettings();
  const { multihop } = useMultihop();
  const { allowLan } = useAllowLan();
  const { condition, policy } = useLocalNetworkAccess();

  return getSettingsGroups({
    hasAccount: status.type === 'ok' && connectedToDaemon,
    splitTunnelingSupported: window.env.platform !== 'darwin' || isMacOs13OrNewer,
    daita: daitaEnabled && 'normal' in relaySettings,
    multihop,
    wireGuard: policy && tunnelOf(policy)?.enabled,
    splitDns: getSplitDnsState(condition, policy?.splitDns.enabled),
    localNetworkSharing: allowLan,
    development: window.env.development,
  });
}

function getSplitDnsState(
  condition: ReturnType<typeof useLocalNetworkAccess>['condition'],
  enabled: boolean | undefined,
): SettingsState['splitDns'] {
  return condition === 'unreadable' || condition === 'split-dns-invalid'
    ? 'needs-attention'
    : enabled;
}
