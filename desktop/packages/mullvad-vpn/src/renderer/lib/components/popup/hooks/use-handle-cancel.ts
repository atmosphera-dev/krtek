import React from 'react';

import { usePopupContext } from '../PopupContext';

// Escape and a click outside ask the popup to close. The state has to know about it right away: the
// close event only comes with the next frame, and would undo what the user has opened by then.
export function useHandleCancel() {
  const { popupRef, open, onOpenChange } = usePopupContext();

  return React.useCallback(
    (event: React.SyntheticEvent<HTMLDialogElement>) => {
      if (!open || event.target !== popupRef.current) return;
      onOpenChange?.(false);
    },
    [popupRef, open, onOpenChange],
  );
}
