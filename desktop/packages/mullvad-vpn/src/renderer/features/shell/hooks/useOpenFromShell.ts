import React from 'react';

import { RoutePath } from '../../../../shared/routes';
import { useHistory } from '../../../lib/history';

// The gear and the account are there on every screen, also on the one they open.
export function useOpenFromShell(route: RoutePath) {
  const history = useHistory();

  return React.useCallback(() => {
    if (history.location.pathname !== route) {
      history.push(route);
    }
  }, [history, route]);
}
