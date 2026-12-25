import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { strings } from '../../../../shared/constants';
import { messages } from '../../../../shared/gettext';
import { Page } from '../../../features/shell';
import { colors, krtekType } from '../../../lib/foundations';

const StyledText = styled.p(krtekType.text, {
  padding: '0 4px',
  color: colors.value,
});

// Placeholder for the screens that add and change the tunnel.
export function WireGuardSettingsView() {
  const wireguard = strings.wireguard;

  return (
    <Page
      title={sprintf(
        // TRANSLATORS: Title of the page with the settings of the user's own WireGuard tunnel.
        // TRANSLATORS: Available placeholders:
        // TRANSLATORS: %(wireguard)s - will be replaced with WireGuard
        messages.pgettext('home-view', '%(wireguard)s settings'),
        { wireguard },
      )}>
      <StyledText>
        {sprintf(
          // TRANSLATORS: Shown while the app can't use the user's own WireGuard tunnel yet.
          // TRANSLATORS: Available placeholders:
          // TRANSLATORS: %(wireguard)s - will be replaced with WireGuard
          messages.pgettext('home-view', '%(wireguard)s tunnels are not available here yet.'),
          { wireguard },
        )}
      </StyledText>
    </Page>
  );
}
