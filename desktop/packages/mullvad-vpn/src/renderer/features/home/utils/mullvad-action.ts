import { messages } from '../../../../shared/gettext';

export type MullvadAction = 'connect' | 'disconnect' | 'reconnect';

/** Nothing but a service that is away can fail to do one of these. It may still do it later. */
export function mullvadActionProblemText(action: MullvadAction): string {
  switch (action) {
    case 'connect':
      return messages.pgettext(
        'home-view',
        'Krtek’s service does not answer. Mullvad may still be off.',
      );
    case 'disconnect':
      return messages.pgettext(
        'home-view',
        'Krtek’s service does not answer. Mullvad may still be on.',
      );
    case 'reconnect':
      return messages.pgettext(
        'home-view',
        'Krtek’s service does not answer. Mullvad may not have reconnected.',
      );
  }
}
