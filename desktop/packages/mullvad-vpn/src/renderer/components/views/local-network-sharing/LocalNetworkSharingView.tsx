import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { LocalRules, SharingWhileConnected } from '../../../features/local-network';
import { Page } from '../../../features/shell';
import { colors } from '../../../lib/foundations';

const StyledDivider = styled.hr({
  width: '100%',
  margin: 0,
  border: 0,
  borderTop: `1px solid ${colors.edge}`,
});

export function LocalNetworkSharingView() {
  return (
    <Page title={messages.pgettext('vpn-settings-view', 'Local network sharing')}>
      <SharingWhileConnected />
      <StyledDivider />
      <LocalRules />
    </Page>
  );
}
