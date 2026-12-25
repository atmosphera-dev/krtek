import React from 'react';

import { useLocalNetworkAccess } from '../../../features/private-networks/hooks';
import { tunnelOf } from '../../../features/private-networks/utils/policy';
import { RangesEditor } from '../../../features/wireguard/components';
import { WireGuardSettingsView } from '../wireguard-settings';

export function WireGuardRangesView() {
  const { policy } = useLocalNetworkAccess();
  const [tunnel] = React.useState(policy && tunnelOf(policy));

  // The page can be restored without a tunnel to go with it.
  return tunnel ? <RangesEditor tunnel={tunnel} /> : <WireGuardSettingsView />;
}
