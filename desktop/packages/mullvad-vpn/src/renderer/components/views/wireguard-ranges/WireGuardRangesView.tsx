import React from 'react';

import { useLocalNetworkAccess } from '../../../features/private-networks/hooks';
import { tunnelOf } from '../../../features/private-networks/utils/policy';
import { RangesEditor } from '../../../features/wireguard/components';
import { usePopOrMain } from '../../../history/hooks';

export function WireGuardRangesView() {
  const { policy } = useLocalNetworkAccess();
  const back = usePopOrMain();
  const [tunnel] = React.useState(policy && tunnelOf(policy));

  // Only after the page was restored without a tunnel to go with it.
  React.useEffect(() => {
    if (!tunnel) {
      back();
    }
  }, [tunnel, back]);

  return tunnel ? <RangesEditor tunnel={tunnel} /> : null;
}
