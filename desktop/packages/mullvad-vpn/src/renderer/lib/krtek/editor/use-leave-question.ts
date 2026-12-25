import React from 'react';

import { Leave, leaveGuard } from '../leave-guard';

/** Holds back the user while there are changes. Nobody can leave in the middle of saving. */
export function useLeaveQuestion(dirty: boolean, saving: boolean) {
  const [question, setQuestion] = React.useState<{ leave: Leave }>();

  React.useEffect(() => {
    if (saving) {
      return leaveGuard.protect(() => {});
    }
    if (dirty) {
      // Asks when the key press is over. The browser closes a dialog that opens during a press of
      // Escape with that same press.
      let timer: ReturnType<typeof setTimeout>;
      const stopProtecting = leaveGuard.protect((leave) => {
        clearTimeout(timer);
        timer = setTimeout(() => setQuestion({ leave }));
      });
      return () => {
        clearTimeout(timer);
        stopProtecting();
      };
    }
    return undefined;
  }, [dirty, saving]);

  const keepEditing = React.useCallback(() => setQuestion(undefined), []);
  const discard = React.useCallback(() => {
    leaveGuard.release();
    setQuestion(undefined);
    question?.leave();
  }, [question]);

  return { asking: question !== undefined, keepEditing, discard };
}
