import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { Page } from '../../../features/shell';
import { Checkbox } from '../../../lib/components/checkbox';
import { colors, krtekType } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import { ActionButton } from '../../../lib/krtek';
import { StyledDeleteText } from './DeleteAccountText';

const StyledStrong = styled.p({
  marginTop: '16px',
  fontWeight: 600,
});

const StyledAgreement = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  marginTop: 'auto',
  padding: '0 4px',
});

const StyledAgreementLabel = styled(Checkbox.Label)(krtekType.body, {
  color: colors.ink,
});

export function DeleteAccountView() {
  const history = useHistory();
  // Asked again when coming back to this page.
  const [agreed, setAgreed] = React.useState(false);
  const next = React.useCallback(
    () => history.push(RoutePath.deleteAccountConfirmation),
    [history],
  );

  return (
    <Page title={messages.gettext('Delete account')}>
      <StyledDeleteText>
        <p>{messages.gettext('You are about to delete your Mullvad VPN account.')}</p>
        <p>{messages.gettext('Deleting your account:')}</p>
        <ul>
          <li>{messages.gettext('You will lose access to this account on all devices.')}</li>
          <li>{messages.gettext('Any remaining time will be null and void.')}</li>
          <li>{messages.gettext('Refunds will not be possible.')}</li>
          <li>{messages.gettext('Account recovery will not be possible.')}</li>
        </ul>
        <StyledStrong>{messages.gettext('Deleting your account cannot be undone.')}</StyledStrong>
      </StyledDeleteText>
      <Checkbox checked={agreed} onCheckedChange={setAgreed}>
        <StyledAgreement>
          <Checkbox.Input />
          <StyledAgreementLabel>
            {messages.gettext(
              'By checking this box I agree to the risks involved with deleting my account',
            )}
          </StyledAgreementLabel>
        </StyledAgreement>
      </Checkbox>
      <ActionButton $variant="main" disabled={!agreed} onClick={next}>
        {messages.gettext('Continue')}
      </ActionButton>
    </Page>
  );
}
