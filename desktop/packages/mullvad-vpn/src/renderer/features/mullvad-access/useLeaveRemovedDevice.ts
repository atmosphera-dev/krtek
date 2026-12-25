import React from 'react';

import { RoutePath } from '../../../shared/routes';
import { useAppContext } from '../../context';
import { useHistory } from '../../lib/history';

// Shared by everything that leads to login after the device was removed, so that the old session is
// ended once and always before a new one can start.
let leaving: Promise<void> | undefined;

export function useLeaveRemovedDevice(): () => Promise<void> {
  const history = useHistory();
  const { leaveRevokedDevice } = useAppContext();

  return React.useCallback(async () => {
    leaving ??= leaveRevokedDevice().finally(() => {
      leaving = undefined;
    });
    await leaving;

    if (history.location.pathname !== RoutePath.login) {
      history.push(RoutePath.login);
    }
  }, [history, leaveRevokedDevice]);
}
