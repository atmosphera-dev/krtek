import { messages } from '../../../../shared/gettext';
import { daemonReturnTimeout } from '../../../../shared/private-networks/types';
import { growingPauses, tryAgain } from '../../../../shared/try-again';

export type MullvadAction = 'connect' | 'disconnect' | 'reconnect';

const FIRST_PAUSE = 500;
const LONGEST_PAUSE = 2000;

/**
 * Does what the user asked for, again and again for ten seconds if it has to be: the service may be
 * restarting. Resolves to false if that never worked. `isWanted` tells whether the user has not
 * asked for anything else meanwhile.
 */
export async function runMullvadAction(
  run: () => Promise<void>,
  isWanted: () => boolean,
): Promise<boolean> {
  let isOver = false;
  let timer: ReturnType<typeof setTimeout>;
  // Also for a service that hangs and never answers.
  const limit = new Promise<undefined>((resolve) => {
    timer = setTimeout(() => {
      isOver = true;
      resolve(undefined);
    }, daemonReturnTimeout);
  });
  const attempt = () => run().then(() => true);
  const pauses = growingPauses(FIRST_PAUSE, LONGEST_PAUSE);
  const done = await Promise.race([tryAgain(attempt, pauses, () => isWanted() && !isOver), limit]);
  clearTimeout(timer!);
  return done ?? !isWanted();
}

/** Nothing but a service that is away can refuse one of these. */
export function mullvadActionProblemText(action: MullvadAction): string {
  switch (action) {
    case 'connect':
      return messages.pgettext(
        'home-view',
        'Mullvad was not turned on: Krtek’s service does not answer.',
      );
    case 'disconnect':
      return messages.pgettext(
        'home-view',
        'Mullvad was not turned off: Krtek’s service does not answer.',
      );
    case 'reconnect':
      return messages.pgettext(
        'home-view',
        'Mullvad did not reconnect: Krtek’s service does not answer.',
      );
  }
}
