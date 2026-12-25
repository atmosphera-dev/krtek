import React from 'react';
import styled from 'styled-components';

import { formatRelativeDate } from '../../../../shared/date-helper';
import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { colors, krtekRadius, krtekType } from '../../../lib/foundations';
import { useInterval } from '../../../lib/hooks';
import { MaterialIcon } from '../../../lib/krtek';
import { formatDeviceName } from '../../../lib/utils';
import { useSelector } from '../../../redux/store';
import { getMullvadAccess } from '../../mullvad-access';
import { useOpenFromShell } from '../hooks';

const StyledPill = styled.button(krtekType.text, {
  display: 'flex',
  alignItems: 'center',
  gap: 'var(--shell-account-gap)',
  minWidth: 0,
  height: '36px',
  padding: '0 12px 0 10px',
  border: `1px solid ${colors.edge}`,
  borderRadius: krtekRadius.pill,
  backgroundColor: colors.panel,
  color: colors.ink,
  fontSize: 'var(--shell-account-font-size)',
  whiteSpace: 'nowrap',
  '&:not(:disabled):hover': {
    backgroundColor: colors.edge,
  },
  '&:disabled': {
    opacity: 0.36,
  },
  '&:focus-visible': {
    outline: `2px solid ${colors.ink}`,
    outlineOffset: '2px',
  },
});

const StyledPillContent = styled.span({
  display: 'flex',
  alignItems: 'center',
  gap: 'var(--shell-account-gap)',
  minWidth: 0,
});

const StyledDeviceName = styled.span({
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  color: colors.value,
});

const StyledDivider = styled.span({
  flex: 'none',
  width: '1px',
  height: '18px',
  backgroundColor: colors.edge,
});

const StyledOutOfTime = styled.span({
  flex: 'none',
  color: colors.nosePink,
});

const StyledTimeLeft = styled.span({
  flex: 'none',
});

const TIME_LEFT_UPDATE_INTERVAL = 60 * 60 * 1_000;

export function AccountPill() {
  const connectedToDaemon = useSelector((state) => state.userInterface.connectedToDaemon);
  const access = useSelector((state) => getMullvadAccess(state.account.status));

  return access === 'logged-out' || access === 'device-removed' ? (
    <LogInPill disabled={!connectedToDaemon} />
  ) : (
    <DevicePill disabled={!connectedToDaemon} outOfTime={access === 'out-of-time'} />
  );
}

function LogInPill({ disabled }: { disabled: boolean }) {
  const openLogin = useOpenFromShell(RoutePath.login);

  return (
    <StyledPill type="button" disabled={disabled} onClick={openLogin} data-testid="account-button">
      <MaterialIcon name="account-circle" size={18} />
      <span>{messages.gettext('Log in')}</span>
    </StyledPill>
  );
}

function DevicePill({ disabled, outOfTime }: { disabled: boolean; outOfTime: boolean }) {
  const openAccount = useOpenFromShell(RoutePath.account);
  const deviceName = useSelector((state) => state.account.deviceName);
  const expiry = useSelector((state) => state.account.expiry);
  const contentId = React.useId();

  return (
    <StyledPill
      type="button"
      disabled={disabled}
      onClick={openAccount}
      aria-label={messages.gettext('Account settings')}
      aria-describedby={contentId}
      data-testid="account-button">
      <MaterialIcon name="account-circle" size={18} />
      <StyledPillContent id={contentId}>
        {deviceName && <StyledDeviceName>{formatDeviceName(deviceName)}</StyledDeviceName>}
        {deviceName && (outOfTime || expiry) && <StyledDivider />}
        {outOfTime ? (
          <StyledOutOfTime>{messages.pgettext('connect-view', 'Out of time')}</StyledOutOfTime>
        ) : (
          // A new expiry starts from the current time again.
          expiry && <TimeLeft key={expiry} expiry={expiry} />
        )}
      </StyledPillContent>
    </StyledPill>
  );
}

function TimeLeft({ expiry }: { expiry: string }) {
  const [now, setNow] = React.useState(() => Date.now());
  useInterval(() => setNow(Date.now()), TIME_LEFT_UPDATE_INTERVAL);

  return (
    <StyledTimeLeft data-testid="time-left">
      {formatRelativeDate(now, expiry, { suffix: true })}
    </StyledTimeLeft>
  );
}
