import React from 'react';
import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { useHistory } from '../../../lib/history';
import { ActionRow, Group, SwitchRow } from '../../../lib/krtek';
import { useWireGuard } from '../../wireguard';
import { useHomeState } from '../hooks';
import { getStatusColor, getWireGuardRowLabel, wireGuardName } from '../utils';

// Always the same two rows. The second one only changes after the user adds or deletes a tunnel.
export function WireGuardGroup() {
  const history = useHistory();
  const { wireGuard: summary, setEnabled } = useWireGuard();
  const { wireGuard: status } = useHomeState();
  const { tunnel, saving = false } = summary;
  const enabled = tunnel?.enabled ?? false;

  const toggle = React.useCallback(() => setEnabled(!enabled), [setEnabled, enabled]);
  const openSettings = React.useCallback(
    () => history.push(RoutePath.wireGuardSettings),
    [history],
  );

  return (
    <Group aria-label={wireGuardName} data-testid="wireguard-group">
      <SwitchRow
        icon="vpn-key"
        title={wireGuardName}
        subtitle={getWireGuardRowLabel(status, summary)}
        subtitleColor={getStatusColor(status)}
        checked={enabled}
        disabled={!tunnel || saving}
        onToggle={toggle}
        data-testid="wireguard-switch"
      />
      {tunnel ? (
        <ActionRow
          icon="alt-route"
          // TRANSLATORS: The address ranges that WireGuard is used for.
          title={messages.pgettext('home-view', 'Routed ranges')}
          value={tunnel.routedRanges.join(', ')}
          opensPage
          onClick={openSettings}
          data-testid="wireguard-row"
        />
      ) : (
        <ActionRow
          icon="add"
          title={sprintf(
            // TRANSLATORS: The row on the main screen that opens the ways to add a tunnel.
            // TRANSLATORS: Available placeholders:
            // TRANSLATORS: %(wireguard)s - will be replaced with WireGuard
            messages.pgettext('home-view', 'Add %(wireguard)s tunnel'),
            { wireguard: wireGuardName },
          )}
          opensPage
          onClick={openSettings}
          data-testid="wireguard-row"
        />
      )}
    </Group>
  );
}
