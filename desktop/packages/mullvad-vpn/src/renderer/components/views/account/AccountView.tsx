import { useEffect } from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { useAppContext } from '../../../context';
import { AccountDetails, AccountMenu } from '../../../features/account';
import { Page } from '../../../features/shell';
import { useExclusiveTask } from '../../../lib/hooks';
import { OutlinedDangerButton } from '../../../lib/krtek';
import { useEffectEvent } from '../../../lib/utility-hooks';

const StyledLogOutButton = styled(OutlinedDangerButton)({
  marginTop: 'auto',
});

export function AccountView() {
  const { updateAccountData, logout } = useAppContext();

  const onMount = useEffectEvent(() => updateAccountData());
  useEffect(() => onMount(), []);

  const [logOut, loggingOut] = useExclusiveTask(async () => {
    await logout('gui-logout-button');
  });

  return (
    <Page
      title={
        // TRANSLATORS: Title label in navigation bar
        messages.pgettext('account-view', 'Account')
      }
      actions={<AccountMenu />}>
      <AccountDetails />
      <StyledLogOutButton disabled={loggingOut} onClick={logOut}>
        {
          // TRANSLATORS: Button label for logging out.
          messages.pgettext('account-view', 'Log out')
        }
      </StyledLogOutButton>
    </Page>
  );
}
