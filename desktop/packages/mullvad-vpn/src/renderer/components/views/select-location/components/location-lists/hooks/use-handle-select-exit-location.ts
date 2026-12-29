import React from 'react';

import { RoutePath } from '../../../../../../../shared/routes';
import { useMullvadAction } from '../../../../../../features/home/MullvadActionContext';
import { useRelayLocations } from '../../../../../../features/locations/hooks';
import type { AnyLocation } from '../../../../../../features/locations/types';
import { TransitionType, useHistory } from '../../../../../../lib/history';

export function useHandleSelectExitLocation() {
  const { selectExitRelayLocation } = useRelayLocations();
  const history = useHistory();
  const { runMullvad } = useMullvadAction();

  const handleSelectExitLocation = React.useCallback(
    async (location: AnyLocation) => {
      history.push(RoutePath.main, {
        transition: TransitionType.dismiss,
      });
      await selectExitRelayLocation(location.details);
      await runMullvad('connect');
    },
    [history, runMullvad, selectExitRelayLocation],
  );

  return handleSelectExitLocation;
}
