import { messages } from '../../../../shared/gettext';
import { tryAgain } from '../../../../shared/try-again';

export type MullvadAction = 'connect' | 'disconnect' | 'reconnect';

// The service may only be busy for a moment.
const PAUSES = [500, 1000, 2000];

/**
 * Does what the user asked for, some times if it has to be. Resolves to false if that never worked.
 * `isWanted` tells whether the user has not asked for anything else meanwhile.
 */
export async function runMullvadAction(
  run: () => Promise<void>,
  isWanted: () => boolean,
): Promise<boolean> {
  const done = await tryAgain(() => run().then(() => true), PAUSES, isWanted);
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
