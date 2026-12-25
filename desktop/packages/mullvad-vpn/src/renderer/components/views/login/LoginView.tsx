import React, { useCallback } from 'react';
import { sprintf } from 'sprintf-js';
import styled from 'styled-components';

import { Url } from '../../../../shared/constants';
import { AccountDataError, AccountNumber } from '../../../../shared/daemon-rpc-types';
import { messages } from '../../../../shared/gettext';
import { useAppContext } from '../../../context';
import { usePopOrMain } from '../../../history/hooks';
import { formatAccountNumber, maskAccountNumber } from '../../../lib/account';
import useActions from '../../../lib/actionsHook';
import { Button, Flex, Spinner, Text } from '../../../lib/components';
import { View } from '../../../lib/components/view';
import { formatHtml } from '../../../lib/html-formatter';
import { MaterialIcon, TextAction } from '../../../lib/krtek';
import accountActions from '../../../redux/account/actions';
import { LoginState } from '../../../redux/account/reducers';
import { useSelector } from '../../../redux/store';
import { AppNavigationHeader } from '../..';
import CustomScrollbars from '../../CustomScrollbars';
import { BackAction } from '../../keyboard-navigation';
import ClearAccountHistoryDialog from './ClearAccountHistoryDialog';
import CreateAccountDialog from './CreateAccountDialog';
import { isBlockingInternet } from './is-blocking-internet';
import {
  StyledAccountInputBox,
  StyledBlockMessage,
  StyledFields,
  StyledForgetButton,
  StyledForm,
  StyledIconButton,
  StyledInput,
  StyledInputLabel,
  StyledOr,
  StyledSavedAccount,
  StyledSavedAccountButton,
  StyledSavedAccountSlot,
  StyledStatus,
} from './LoginStyles';

const StyledCustomScrollbars = styled(CustomScrollbars)({
  flex: 1,
});

export function LoginView() {
  const back = usePopOrMain();
  const { openUrl, login, clearAccountHistory, createNewAccount } = useAppContext();
  const { resetLoginError, updateAccountNumber } = useActions(accountActions);

  const { accountNumber, accountHistory, status } = useSelector((state) => state.account);

  const tunnelState = useSelector((state) => state.connection.status);
  const showBlockMessage = isBlockingInternet(tunnelState);

  const isPerformingPostUpgrade = useSelector(
    (state) => state.userInterface.isPerformingPostUpgrade,
  );

  return (
    <Login
      back={back}
      accountNumber={accountNumber}
      accountHistory={accountHistory}
      loginState={status}
      showBlockMessage={showBlockMessage}
      openExternalLink={openUrl}
      login={login}
      resetLoginError={resetLoginError}
      updateAccountNumber={updateAccountNumber}
      clearAccountHistory={clearAccountHistory}
      createNewAccount={createNewAccount}
      isPerformingPostUpgrade={isPerformingPostUpgrade}
    />
  );
}

interface IProps {
  back: () => void;
  accountNumber?: AccountNumber;
  accountHistory?: AccountNumber;
  loginState: LoginState;
  showBlockMessage: boolean;
  openExternalLink: (type: Url) => void;
  login: (accountNumber: AccountNumber) => void;
  resetLoginError: () => void;
  updateAccountNumber: (accountNumber: AccountNumber) => void;
  clearAccountHistory: () => Promise<void>;
  createNewAccount: () => void;
  isPerformingPostUpgrade?: boolean;
}

interface IState {
  numberHidden: boolean;
  // Stays as it was while logging in, so that nothing moves then.
  hasSavedAccount: boolean;
  clearAccountHistoryDialogVisible: boolean;
  createAccountDialogVisible: boolean;
}

const MIN_ACCOUNT_NUMBER_LENGTH = 10;

class Login extends React.Component<IProps, IState> {
  public state: IState = {
    numberHidden: false,
    hasSavedAccount: false,
    clearAccountHistoryDialogVisible: false,
    createAccountDialogVisible: false,
  };

  private accountInput = React.createRef<HTMLInputElement>();
  private shouldResetLoginError = false;

  constructor(props: IProps) {
    super(props);

    if (props.loginState.type === 'failed') {
      this.shouldResetLoginError = true;
    }
  }

  public static getDerivedStateFromProps(props: IProps): Partial<IState> | null {
    return allowsInteraction(props)
      ? { hasSavedAccount: props.accountHistory !== undefined }
      : null;
  }

  public componentDidUpdate(prevProps: IProps, _prevState: IState) {
    if (
      this.props.loginState.type !== prevProps.loginState.type &&
      this.props.loginState.type === 'failed'
    ) {
      this.shouldResetLoginError = true;

      // focus on login field when failed to log in
      this.accountInput.current?.focus();
    }
  }

  public render() {
    return (
      <View backgroundColor="darkBlue">
        <BackAction action={this.props.back}>
          <AppNavigationHeader title={this.formTitle()} aria-live="polite" />
          <StyledCustomScrollbars fillContainer>
            <View.Content>
              <View.Container
                flexDirection="column"
                horizontalMargin="medium"
                gap="medium"
                padding={{ top: 'tiny' }}>
                {this.createLoginForm()}
                <StyledOr>
                  {
                    // TRANSLATORS: Text shown between two horizontal lines above the "create account" button.
                    // TRANSLATORS: In this context it is used to separate the users alternative of logging in
                    // TRANSLATORS: or creating a new account, "Login or Create a new account".
                    messages.pgettext('login-view', 'Or')
                  }
                </StyledOr>
                {this.createFooter()}
                {/* Last, so that nothing moves when the internet gets blocked. */}
                {this.props.showBlockMessage && <BlockMessage />}
              </View.Container>
            </View.Content>
          </StyledCustomScrollbars>
        </BackAction>
      </View>
    );
  }

  private toggleNumberHidden = () => {
    this.setState(({ numberHidden }) => ({ numberHidden: !numberHidden }));
  };

  private onSubmit = (event?: React.FormEvent) => {
    event?.preventDefault();

    if (this.accountNumberValid()) {
      this.props.login(this.props.accountNumber!);
    }
  };

  private onInputChange = (accountNumber: string) => {
    // reset error when user types in the new account number
    if (this.shouldResetLoginError) {
      this.shouldResetLoginError = false;
      this.props.resetLoginError();
    }

    this.props.updateAccountNumber(accountNumber);
  };

  private formTitle() {
    if (this.props.isPerformingPostUpgrade) {
      return messages.pgettext('login-view', 'Upgrading...');
    }

    switch (this.props.loginState.type) {
      case 'logging in':
      case 'too many devices':
        return this.props.loginState.method === 'existing_account'
          ? messages.pgettext('login-view', 'Logging in...')
          : messages.pgettext('login-view', 'Creating account...');
      case 'failed':
        return this.props.loginState.method === 'existing_account'
          ? messages.pgettext('login-view', 'Login failed')
          : messages.pgettext('login-view', 'Error');
      case 'ok':
        return this.props.loginState.method === 'existing_account'
          ? messages.pgettext('login-view', 'Logged in')
          : messages.pgettext('login-view', 'Account created');
      default:
        return messages.gettext('Log in');
    }
  }

  // What happens with the login, or why it failed.
  private statusText() {
    if (this.props.isPerformingPostUpgrade) {
      return messages.pgettext('login-view', 'Finishing upgrade.');
    }

    switch (this.props.loginState.type) {
      case 'failed':
        return this.props.loginState.method === 'existing_account'
          ? this.errorString(this.props.loginState.error)
          : messages.pgettext('login-view', 'Failed to create account');
      case 'too many devices':
        return messages.pgettext('login-view', 'Too many devices');
      case 'logging in':
        return this.props.loginState.method === 'existing_account'
          ? messages.pgettext('login-view', 'Checking account number')
          : messages.pgettext('login-view', 'Please wait');
      case 'ok':
        return this.props.loginState.method === 'existing_account'
          ? messages.pgettext('login-view', 'Valid account number')
          : messages.pgettext('login-view', 'Logged in');
      default:
        return undefined;
    }
  }

  private errorString(error: AccountDataError['error']): string {
    switch (error) {
      case 'invalid-account':
        // TRANSLATORS: Error message shown above login input when trying to login with a
        // TRANSLATORS: non-existent account number.
        return messages.pgettext('login-view', 'Invalid account number');
      case 'too-many-devices':
        // TRANSLATORS: Error message shown above login input when trying to login to an account
        // TRANSLATORS: with too many registered devices.
        return messages.pgettext('login-view', 'Too many devices');
      case 'list-devices':
        // TRANSLATORS: Error message shown trying to login but the app fails
        // TRANSLATORS: to fetch the list of registered devices.
        return messages.gettext('Failed to fetch list of devices');
      case 'communication':
        return 'api.mullvad.net is blocked, please check your firewall';
      default:
        return messages.pgettext('login-view', 'Unknown error');
    }
  }

  private isWaiting() {
    return this.props.isPerformingPostUpgrade || this.props.loginState.type === 'logging in';
  }

  private allowInteraction() {
    return allowsInteraction(this.props);
  }

  private allowCreateAccount() {
    const { accountNumber } = this.props;
    return this.allowInteraction() && (accountNumber === undefined || accountNumber.length === 0);
  }

  private accountNumberValid(): boolean {
    const { accountNumber } = this.props;
    return accountNumber !== undefined && accountNumber.length >= MIN_ACCOUNT_NUMBER_LENGTH;
  }

  private onSelectAccountFromHistory = (accountNumber: string) => {
    this.props.updateAccountNumber(accountNumber);
    this.props.login(accountNumber);
  };

  private onClearAccountHistory = () => {
    this.setState({ clearAccountHistoryDialogVisible: true });
  };

  private onConfirmClearAccountHistory = () => {
    this.hideClearAccountHistoryDialog();
    void this.clearAccountHistory();
  };

  private hideClearAccountHistoryDialog = () => {
    this.setState({ clearAccountHistoryDialogVisible: false });
  };

  private async clearAccountHistory() {
    try {
      await this.props.clearAccountHistory();

      // TODO: Remove account from memory
    } catch {
      // TODO: Show error
    }
  }

  private onCreateNewAccount = () => {
    if (this.props.accountHistory !== undefined) {
      this.setState({ createAccountDialogVisible: true });
    } else {
      this.onConfirmCreateNewAccount();
    }
  };

  private onConfirmCreateNewAccount = () => {
    this.props.createNewAccount();
    this.hideCreateAccountDialog();
  };

  private hideCreateAccountDialog = () => {
    this.setState({ createAccountDialogVisible: false });
  };

  private setCreateAccountDialogVisible = (visible: boolean) => {
    this.setState({ createAccountDialogVisible: visible });
  };

  private createLoginForm() {
    const inputId = 'account-number-input';
    const statusId = 'login-status';
    const allowInteraction = this.allowInteraction();
    const allowLogin = allowInteraction && this.accountNumberValid();
    const { numberHidden, hasSavedAccount } = this.state;
    const { accountHistory } = this.props;
    const failed = this.props.loginState.type === 'failed';
    const hasError = failed && this.props.loginState.method === 'existing_account';

    return (
      <>
        <StyledForm onSubmit={this.onSubmit}>
          <StyledFields>
            <StyledInputLabel htmlFor={inputId}>
              {messages.pgettext('account-view', 'Account number')}
            </StyledInputLabel>
            <StyledAccountInputBox $disabled={!allowInteraction} $error={hasError}>
              <StyledInput
                id={inputId}
                allowedCharacters="[0-9]"
                separator=" "
                groupLength={4}
                placeholder="0000 0000 0000 0000"
                value={this.props.accountNumber || ''}
                disabled={!allowInteraction}
                handleChange={this.onInputChange}
                autoFocus={true}
                ref={this.accountInput}
                aria-describedby={statusId}
                aria-invalid={hasError}
                $hidden={numberHidden}
              />
              <StyledIconButton
                type="button"
                onClick={this.toggleNumberHidden}
                aria-label={
                  numberHidden
                    ? messages.pgettext('accessibility', 'Show account number')
                    : messages.pgettext('accessibility', 'Hide account number')
                }>
                <MaterialIcon name={numberHidden ? 'visibility-off' : 'visibility'} />
              </StyledIconButton>
            </StyledAccountInputBox>
            <StyledStatus id={statusId} role="status" $error={failed} data-testid="subtitle">
              {this.isWaiting() && <Spinner size="small" />}
              {this.statusText()}
            </StyledStatus>
            {hasSavedAccount && (
              <StyledSavedAccountSlot>
                {accountHistory && (
                  <SavedAccount
                    accountNumber={accountHistory}
                    disabled={!allowInteraction}
                    onSelect={this.onSelectAccountFromHistory}
                    onForget={this.onClearAccountHistory}
                  />
                )}
              </StyledSavedAccountSlot>
            )}
          </StyledFields>
          <Button type="submit" color="success" disabled={!allowLogin}>
            <Button.Text>{messages.gettext('Log in')}</Button.Text>
          </Button>
        </StyledForm>

        <ClearAccountHistoryDialog
          open={this.state.clearAccountHistoryDialogVisible}
          onOpenChange={this.hideClearAccountHistoryDialog}
          onConfirm={this.onConfirmClearAccountHistory}
        />
      </>
    );
  }

  private createFooter() {
    return (
      <>
        <Flex justifyContent="center">
          <TextAction onClick={this.onCreateNewAccount} disabled={!this.allowCreateAccount()}>
            {messages.pgettext('login-view', 'Create new account')}
          </TextAction>
        </Flex>
        <CreateAccountDialog
          open={this.state.createAccountDialogVisible}
          onOpenChange={this.setCreateAccountDialogVisible}
          onConfirm={this.onConfirmCreateNewAccount}
        />
      </>
    );
  }
}

function allowsInteraction({
  isPerformingPostUpgrade,
  loginState,
}: Pick<IProps, 'isPerformingPostUpgrade' | 'loginState'>) {
  return (
    !isPerformingPostUpgrade &&
    loginState.type !== 'logging in' &&
    loginState.type !== 'ok' &&
    loginState.type !== 'too many devices'
  );
}

interface SavedAccountProps {
  accountNumber: AccountNumber;
  disabled: boolean;
  onSelect: (accountNumber: AccountNumber) => void;
  onForget: () => void;
}

// Logs in with the account that was used before.
function SavedAccount({ accountNumber, disabled, onSelect, onForget }: SavedAccountProps) {
  const handleSelect = useCallback(() => onSelect(accountNumber), [accountNumber, onSelect]);
  const itemId = React.useId();
  const label = formatAccountNumber(accountNumber);

  return (
    <StyledSavedAccount>
      <StyledSavedAccountButton
        id={itemId}
        onClick={handleSelect}
        type="button"
        disabled={disabled}
        aria-label={sprintf(
          // TRANSLATORS: This is used by screenreaders to communicate logging in with a saved account number.
          // TRANSLATORS: Available placeholders:
          // TRANSLATORS: %(accountNumber)s - the saved account number
          messages.pgettext('accessibility', 'Login with account number %(accountNumber)s'),
          {
            accountNumber: label,
          },
        )}>
        {maskAccountNumber(accountNumber)}
      </StyledSavedAccountButton>
      <StyledForgetButton
        onClick={onForget}
        type="button"
        disabled={disabled}
        aria-controls={itemId}
        aria-label={sprintf(
          // TRANSLATORS: This is used by screenreaders to communicate the "x" button next to a saved account number.
          // TRANSLATORS: Available placeholders:
          // TRANSLATORS: %(accountNumber)s - the account number to the left of the button
          messages.pgettext('accessibility', 'Forget account number %(accountNumber)s'),
          {
            accountNumber: label,
          },
        )}>
        <MaterialIcon name="close" size={20} />
      </StyledForgetButton>
    </StyledSavedAccount>
  );
}

function BlockMessage() {
  const { setLockdownMode, disconnectTunnel } = useAppContext();
  const tunnelState = useSelector((state) => state.connection.status);
  const lockdownMode = tunnelState.state === 'disconnected' && tunnelState.lockedDown;

  const unlock = useCallback(() => {
    if (lockdownMode) {
      void setLockdownMode(false);
    }

    if (tunnelState.state === 'error') {
      void disconnectTunnel('gui-login-unblock');
    }
  }, [lockdownMode, tunnelState, setLockdownMode, disconnectTunnel]);

  const lockdownModeSettingName = messages.pgettext('vpn-settings-view', 'Lockdown mode');
  const message = formatHtml(
    lockdownMode
      ? sprintf(
          // TRANSLATORS: This is a warning message shown when the app is blocking the users
          // TRANSLATORS: internet connection while logged out.
          // TRANSLATORS: Available placeholder:
          // TRANSLATORS: %(lockdownModeSettingName)s - The translation of "Lockdown mode"
          messages.pgettext(
            'login-view',
            '<b>%(lockdownModeSettingName)s</b> is enabled. Disable it to unblock your connection.',
          ),
          { lockdownModeSettingName },
        )
      : // This makes the translator comment appear on it's own line.
        // TRANSLATORS: This is a warning message shown when the app is blocking the users
        // TRANSLATORS: internet connection while logged out.
        messages.pgettext('login-view', 'Our kill switch is currently blocking your connection.'),
  );
  const buttonText = lockdownMode ? messages.gettext('Disable') : messages.gettext('Unblock');

  return (
    <StyledBlockMessage>
      <Text variant="bodySmallSemibold">{messages.gettext('Blocking internet')}</Text>
      <Text variant="labelTiny" color="whiteAlpha60">
        {message}
      </Text>
      <Button color="destructive" onClick={unlock}>
        <Button.Text>{buttonText}</Button.Text>
      </Button>
    </StyledBlockMessage>
  );
}
