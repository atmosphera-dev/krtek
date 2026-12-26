import React from 'react';

import { Leave, leaveGuard } from '../leave-guard';

/**
 * Returns a function that leaves the page after its changes were saved. It does nothing when the page
 * was closed in the meantime, because then it would leave another page and lose the changes there.
 */
export function useLeaveSaved() {
  const isOpen = React.useRef(false);

  React.useEffect(() => {
    isOpen.current = true;
    return () => {
      isOpen.current = false;
    };
  }, []);

  return React.useCallback((leave: Leave) => {
    if (isOpen.current) {
      leaveGuard.release();
      leave();
    }
  }, []);
}
