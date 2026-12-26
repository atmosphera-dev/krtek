import React from 'react';

import log from '../../../shared/logging';
import { useScheduler } from '../../../shared/scheduler';

const COPIED_DURATION = 2000;

/** `copied` is true for a moment, to show that it worked. */
export function useCopyToClipboard(value: string) {
  const [copied, setCopied] = React.useState(false);
  const scheduler = useScheduler();

  const copy = React.useCallback(async () => {
    try {
      await navigator.clipboard.writeText(value);
      scheduler.schedule(() => setCopied(false), COPIED_DURATION);
      setCopied(true);
    } catch (e) {
      const error = e as Error;
      log.error(`Failed to copy to clipboard: ${error.message}`);
    }
  }, [value, scheduler]);

  return { copied, copy };
}
