import {
  useAccountStatus,
  useSettingsDaitaEnabled,
  useSettingsRelaySettings,
  useUserInterfaceConnectedToDaemon,
  useUserInterfaceIsMacOs13OrNewer,
} from '../../../redux/hooks';
import { useSelector } from '../../../redux/store';
import { useAllowLan } from '../../lan-sharing/hooks';
import { useMultihop } from '../../multihop/hooks';
import { useLocalNetworkAccess } from '../../private-networks/hooks';
import { splitDnsNeedsAttention, tunnelOf } from '../../private-networks/utils/policy';
import { getSettingsGroups, SettingsGroup } from '../utils';

export function useSettingsGroups(): SettingsGroup[] {
  const { status } = useAccountStatus();
  const { connectedToDaemon } = useUserInterfaceConnectedToDaemon();
  const { isMacOs13OrNewer } = useUserInterfaceIsMacOs13OrNewer();
  const { daitaEnabled } = useSettingsDaitaEnabled();
  const { relaySettings } = useSettingsRelaySettings();
  const { multihop } = useMultihop();
  const { allowLan } = useAllowLan();
  const { condition, policy } = useLocalNetworkAccess();
  const localNetworkStatus = useSelector((state) => state.privateNetworks.localNetworkStatus);
  const { splitDns: splitDnsState, blockedDns } = localNetworkStatus ?? {};

  return getSettingsGroups({
    hasAccount: status.type === 'ok' && connectedToDaemon,
    splitTunnelingSupported: window.env.platform !== 'darwin' || isMacOs13OrNewer,
    daita: daitaEnabled && 'normal' in relaySettings,
    multihop,
    wireGuard: policy && tunnelOf(policy)?.enabled,
    splitDns: splitDnsNeedsAttention(condition, splitDnsState, blockedDns)
      ? 'needs-attention'
      : policy?.splitDns.enabled,
    localNetworkSharing: allowLan,
    development: window.env.development,
  });
}
