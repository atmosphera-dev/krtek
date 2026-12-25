import React from 'react';

import { RoutePath } from '../../../shared/routes';
import { useAppContext } from '../../context';
import { useHistory } from '../../lib/history';

// Shared by everything that leads to login after the device was removed, so that the old session is
// ended once and always before a new one can start.
let leaving: Promise<boolean> | undefined;

export function useLeaveRemovedDevice(): () => Promise<void> {
  const history = useHistory();
  const { leaveRevokedDevice } = useAppContext();

  return React.useCallback(async () => {
    leaving ??= leaveRevokedDevice().finally(() => {
      leaving = undefined;
    });
    const startLocation = history.location;
    const left = await leaving;

    // Whatever the user opened in the meantime stays open.
    const opened = history.location.key !== startLocation.key;
    if (left && !opened && startLocation.pathname !== RoutePath.login) {
      history.push(RoutePath.login);
    }
  }, [history, leaveRevokedDevice]);
}
