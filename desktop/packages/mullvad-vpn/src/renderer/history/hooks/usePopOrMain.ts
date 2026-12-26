import React from 'react';

import { RoutePath } from '../../../shared/routes';
import { TransitionType, useHistory } from '../../lib/history';

// Goes to the screen before, or to the main screen when there is none. A screen that was opened by a
// reset of the history has nothing before it.
export const usePopOrMain = () => {
  const history = useHistory();

  return React.useCallback(() => {
    if (history.canGo(-1)) {
      history.pop();
    } else {
      history.reset(RoutePath.main, { transition: TransitionType.pop });
    }
  }, [history]);
};
