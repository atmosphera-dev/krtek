import { useEffect } from 'react';

import useActions from '../../../lib/actionsHook';
import userInterfaceActions from '../../../redux/userinterface/actions';

/** Keeps the page open while the daemon is away, instead of going to the launch screen. */
export function useKeepPage(keep: boolean) {
  const { keepPage, releasePage } = useActions(userInterfaceActions);

  useEffect(() => {
    if (!keep) {
      return undefined;
    }
    keepPage();
    return () => void releasePage();
  }, [keep, keepPage, releasePage]);
}
