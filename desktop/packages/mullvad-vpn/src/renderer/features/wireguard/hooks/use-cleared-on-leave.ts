import React from 'react';

import { clearFields } from '../utils/clear-fields';

/** Empties every field of a form when its page is left, whichever way that happens. */
export function useClearedOnLeave() {
  const ref = React.useRef<HTMLFormElement>(null);

  React.useLayoutEffect(() => {
    const form = ref.current;
    return () => clearFields(form ? Array.from(form.elements) : []);
  }, []);

  return ref;
}
