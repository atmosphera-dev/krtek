import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import {
  getDeleteProblemText,
  getLostTimeText,
  normalizeAccountNumber,
} from '../../../features/account/utils';
import { colors } from '../../../lib/foundations';
import { TransitionType, useHistory } from '../../../lib/history';
import { formatHtml } from '../../../lib/html-formatter';
import { FilledField, IconOnlyButton, MaterialIcon } from '../../../lib/krtek';
import { EditorPage } from '../../../lib/krtek/editor';
import { useSelector } from '../../../redux/store';
import { StyledDeleteText } from './DeleteAccountText';
import { useDeleteAccount } from './use-delete-account';

const StyledLostTime = styled.div({
  display: 'flex',
  gap: '8px',
  marginTop: '12px',
});

const StyledFieldLine = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
});

export function DeleteAccountConfirmationView() {
  const history = useHistory();
  const { deleting, problem, confirm, clearProblem } = useDeleteAccount();
  const numberDiffers = problem === 'number-differs';
  const expiry = useSelector((state) => state.account.expiry);
  const [openedAt] = React.useState(() => Date.now());
  const lostTime = getLostTimeText(expiry, openedAt);

  const [input, setInput] = React.useState('');
  const [hidden, setHidden] = React.useState(true);
  const toggleHidden = React.useCallback(() => setHidden((hidden) => !hidden), []);
  const handleChange = React.useCallback(
    (value: string) => {
      clearProblem();
      setInput(normalizeAccountNumber(value));
    },
    [clearProblem],
  );
  const handleConfirm = React.useCallback(() => confirm(input), [confirm, input]);
  // There is no account to go back to.
  const showDeleted = React.useCallback(
    () => history.reset(RoutePath.accountDeleted, { transition: TransitionType.push }),
    [history],
  );

  return (
    <EditorPage
      title={messages.gettext('Delete account')}
      // Only a number was typed, so there is nothing to lose.
      dirty={false}
      saving={deleting}
      errorText={problem && !numberDiffers ? getDeleteProblemText(problem) : undefined}
      saveText={messages.gettext('Delete')}
      destructive
      onSave={handleConfirm}
      onSaved={showDeleted}>
      <StyledDeleteText>
        <p>{formatHtml(messages.gettext('<b>Warning:</b>'))}</p>
        <ul>
          <li>{formatHtml(messages.gettext('<b>This action cannot be undone.</b>'))}</li>
          <li>
            {formatHtml(
              messages.gettext('<b>You will lose access to this account on all devices.</b>'),
            )}
          </li>
          <li>{formatHtml(messages.gettext('<b>Account recovery will not be possible.</b>'))}</li>
        </ul>
        {lostTime && (
          <StyledLostTime>
            <MaterialIcon name="error" color={colors.hatYellow} />
            <p>{lostTime}</p>
          </StyledLostTime>
        )}
      </StyledDeleteText>
      <StyledDeleteText>
        <p>
          {messages.gettext(
            'To delete your Mullvad VPN account, please enter your account number below.',
          )}
        </p>
      </StyledDeleteText>
      <StyledFieldLine>
        <FilledField
          secret={hidden}
          inputMode="numeric"
          label={messages.gettext('Enter account number digits')}
          problemText={numberDiffers ? getDeleteProblemText(problem) : undefined}
          value={input}
          readOnly={deleting}
          onValueChange={handleChange}
          data-testid="account-number-input"
        />
        <IconOnlyButton
          icon={hidden ? 'visibility' : 'visibility-off'}
          aria-label={
            hidden
              ? messages.pgettext('accessibility', 'Show account number')
              : messages.pgettext('accessibility', 'Hide account number')
          }
          onClick={toggleHidden}
        />
      </StyledFieldLine>
    </EditorPage>
  );
}
