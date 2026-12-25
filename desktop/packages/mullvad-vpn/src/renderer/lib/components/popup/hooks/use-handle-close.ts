import React from 'react';

import { usePopupContext } from '../PopupContext';

export function useHandleClose() {
  const { popupRef, open, onOpenChange } = usePopupContext();

  return React.useCallback(() => {
    // The event can be about closing it earlier, when it was opened again in the meantime.
    if (!open || popupRef.current?.open) return;
    onOpenChange?.(false);
  }, [popupRef, open, onOpenChange]);
}
