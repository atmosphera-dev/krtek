import React from 'react';

import { useLocalNetworkAccess } from '../../../features/private-networks/hooks';
import { tunnelOf } from '../../../features/private-networks/utils/policy';
import { ConditionsEditor } from '../../../features/wireguard/components';
import { WireGuardSettingsView } from '../wireguard-settings';

export function WireGuardAutoSwitchView() {
  const { policy } = useLocalNetworkAccess();
  // The editor compares with what was stored when it opened, whatever changes meanwhile.
  const [opened] = React.useState(policy && tunnelOf(policy) ? policy : undefined);

  // The page can be restored without a tunnel to go with it.
  return opened ? <ConditionsEditor opened={opened} /> : <WireGuardSettingsView />;
}
