import React from 'react';

import { isBackKey } from '../../../features/shell/utils';
import { useHistory } from '../../../lib/history';
import { isPlatform } from '../../../utils';
import { BackActionFn } from '../KeyboardNavigation';

export function useHandleKeyDown(backAction: BackActionFn | undefined) {
  const { pop } = useHistory();
  const isMacOS = isPlatform('darwin');

  return React.useCallback(
    (event: KeyboardEvent) => {
      const modifierKey = isMacOS ? event.metaKey : event.altKey;
      const goesBack = isBackKey({
        key: event.key,
        modifier: modifierKey,
        isComposing: event.isComposing,
        defaultPrevented: event.defaultPrevented,
        dialogOpen: document.querySelector('dialog[open]') !== null,
      });
      if (goesBack && backAction) {
        // The key is used up. Otherwise Escape would also close a dialog that this opens.
        event.preventDefault();
        backAction();
      } else if (window.env.development) {
        if (event.key === 'h' && event.shiftKey && modifierKey) {
          pop(true);
        }
      }
    },
    [isMacOS, backAction, pop],
  );
}
