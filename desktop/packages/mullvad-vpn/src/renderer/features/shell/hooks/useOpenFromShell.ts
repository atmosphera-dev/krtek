import React from 'react';

import { RoutePath } from '../../../../shared/routes';
import { useHistory } from '../../../lib/history';

// The gear and the account are there on every screen, also on the ones that they open.
export function useOpenFromShell(route: RoutePath, sameScreens?: readonly string[]) {
  const history = useHistory();

  return React.useCallback(() => {
    const currentPath = history.location.pathname;
    if (currentPath !== route && !sameScreens?.includes(currentPath)) {
      history.push(route);
    }
  }, [history, route, sameScreens]);
}
