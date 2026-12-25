import React from 'react';

import { useLocalNetworkAccess } from '../../../features/private-networks/hooks';
import { tunnelOf } from '../../../features/private-networks/utils/policy';
import { ConditionsEditor } from '../../../features/wireguard/components';
import { usePopOrMain } from '../../../history/hooks';

export function WireGuardAutoSwitchView() {
  const { policy } = useLocalNetworkAccess();
  const back = usePopOrMain();
  // The editor compares with what was stored when it opened, whatever changes meanwhile.
  const [opened] = React.useState(policy && tunnelOf(policy) ? policy : undefined);

  // Only after the page was restored without a tunnel to go with it.
  React.useEffect(() => {
    if (!opened) {
      back();
    }
  }, [opened, back]);

  return opened ? <ConditionsEditor opened={opened} /> : null;
}
