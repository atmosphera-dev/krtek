import React from 'react';

import { usePopupContext } from '../PopupContext';

export function useEffectSyncOpen() {
  const { popupRef, open, onOpenChange } = usePopupContext();
  // Before anything is drawn, so that Escape is about the popup as soon as there is one.
  React.useLayoutEffect(() => {
    const popup = popupRef.current;
    if (!popup || !popup.isConnected) return;

    if (open && !popup.open) {
      popup.showModal();
    } else if (!open && popup.open) {
      popup.requestClose();
    }
  }, [open, onOpenChange, popupRef]);
}
