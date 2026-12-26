import { sprintf } from 'sprintf-js';

import { strings } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';

export function getWireGuardSettingsTitle(): string {
  return sprintf(
    // TRANSLATORS: Title of the page with the settings of the user's own WireGuard tunnel.
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(wireguard)s - will be replaced with WireGuard
    messages.pgettext('home-view', '%(wireguard)s settings'),
    { wireguard: strings.wireguard },
  );
}
