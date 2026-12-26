import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { Page } from '../../../features/shell';
import { colors, krtekType } from '../../../lib/foundations';
import { TransitionType, useHistory } from '../../../lib/history';
import { IconBadge } from '../../../lib/icon-badge';
import { ActionButton } from '../../../lib/krtek';

const StyledMessage = styled.div(krtekType.text, {
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  gap: '16px',
  margin: 'auto 0',
  textAlign: 'center',
  color: colors.value,
});

const StyledLine = styled.p({
  whiteSpace: 'pre-line',
});

export function AccountDeletedView() {
  const history = useHistory();
  const goToLogin = React.useCallback(() => {
    history.reset(RoutePath.main, { transition: TransitionType.pop });
    history.push(RoutePath.login);
  }, [history]);

  return (
    <Page title={messages.gettext('Account deleted')}>
      <StyledMessage>
        <IconBadge state="positive" />
        <StyledLine>
          {messages
            .gettext('Thanks for being part of our community.\\nPrivacy is for the people!')
            .replaceAll('\\n', '\n')}
        </StyledLine>
      </StyledMessage>
      <ActionButton $variant="main" onClick={goToLogin}>
        {messages.pgettext('device-management', 'Go to login')}
      </ActionButton>
    </Page>
  );
}
