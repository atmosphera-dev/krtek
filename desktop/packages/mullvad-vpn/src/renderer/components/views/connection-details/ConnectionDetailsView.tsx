import { sprintf } from 'sprintf-js';

import { messages } from '../../../../shared/gettext';
import { useHomeState } from '../../../features/home';
import { getInAddress, hasLiveConnection } from '../../../features/home/utils';
import { Page } from '../../../features/shell';
import { Group, ValueRow } from '../../../lib/krtek';
import { useSelector } from '../../../redux/store';

// The rows stay when a value is not known, for example while connecting.
export function ConnectionDetailsView() {
  const { mullvad } = useHomeState();
  const { status, ipv4, ipv6 } = useSelector((state) => state.connection);
  const live = hasLiveConnection(mullvad);

  return (
    <Page title={messages.pgettext('connect-view', 'Connection details')}>
      <Group>
        <ValueRow
          title={messages.pgettext('connection-info', 'In')}
          value={getInAddress(status)}
          data-testid="in-ip"
        />
        <ValueRow
          title={getOutTitle('IPv4')}
          value={live ? ipv4 : undefined}
          data-testid="out-ip"
        />
        <ValueRow
          title={getOutTitle('IPv6')}
          value={live ? ipv6 : undefined}
          data-testid="out-ip"
        />
      </Group>
    </Page>
  );
}

function getOutTitle(ipVersion: string): string {
  return sprintf(
    // TRANSLATORS: Title of the address that websites see.
    // TRANSLATORS: Available placeholders:
    // TRANSLATORS: %(ipVersion)s - "IPv4" or "IPv6"
    messages.pgettext('connection-info', 'Out %(ipVersion)s'),
    { ipVersion },
  );
}
