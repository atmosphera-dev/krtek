import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { RoutePath } from '../../../../shared/routes';
import { formatAccountNumber } from '../../../lib/account';
import { colors, krtekType } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import { useCopyToClipboard } from '../../../lib/hooks';
import { Group, IconOnlyButton, TextButton } from '../../../lib/krtek';
import { formatDeviceName } from '../../../lib/utils';
import { useSelector } from '../../../redux/store';
import { getPaidUntil } from '../utils';

const HIDDEN_NUMBER = '\u2022\u2022\u2022\u2022 '.repeat(4).trim();

const StyledRow = styled.div({
  display: 'flex',
  flexDirection: 'column',
  padding: '8px 8px 8px 16px',
});

const StyledLabel = styled.span(krtekType.text, {
  color: colors.value,
});

// The same height with and without buttons.
const StyledLine = styled.div({
  display: 'flex',
  alignItems: 'center',
  gap: '14px',
  minHeight: '40px',
});

const StyledValue = styled.span<{ $color?: string }>(krtekType.body, (props) => ({
  flex: 1,
  minWidth: 0,
  overflow: 'hidden',
  whiteSpace: 'nowrap',
  textOverflow: 'ellipsis',
  color: props.$color ?? colors.ink,
}));

const StyledNumber = styled(StyledValue)<{ $hidden: boolean }>((props) => ({
  fontVariantNumeric: 'tabular-nums',
  letterSpacing: props.$hidden ? '1px' : 'normal',
  userSelect: props.$hidden ? 'none' : 'text',
}));

const StyledIcons = styled.div({
  display: 'flex',
  gap: '20px',
  paddingRight: '6px',
});

const StyledLink = styled(TextButton)(krtekType.title, {
  alignSelf: 'center',
  padding: '7px 8px',
  textDecoration: 'underline',
  textUnderlineOffset: '3px',
});

const StyledAnnouncement = styled.span({
  position: 'absolute',
  width: '1px',
  height: '1px',
  overflow: 'hidden',
  clipPath: 'inset(50%)',
  whiteSpace: 'nowrap',
});

export function AccountDetails() {
  return (
    <Group>
      <DeviceRow />
      <NumberRow />
      <PaidUntilRow />
    </Group>
  );
}

function useOpenRoute(route: RoutePath) {
  const history = useHistory();
  return React.useCallback(() => history.push(route), [history, route]);
}

function DeviceRow() {
  const deviceName = useSelector((state) => state.account.deviceName);
  const openDevices = useOpenRoute(RoutePath.manageDevices);

  return (
    <StyledRow>
      <StyledLabel>{messages.pgettext('device-management', 'Device name')}</StyledLabel>
      <StyledLine>
        <StyledValue data-testid="device-name">{formatDeviceName(deviceName ?? '')}</StyledValue>
        <StyledLink type="button" onClick={openDevices}>
          {
            // TRANSLATORS: Link text in the account view to navigate to the manage devices view.
            messages.pgettext('account-view', 'Manage devices')
          }
        </StyledLink>
      </StyledLine>
    </StyledRow>
  );
}

function NumberRow() {
  const accountNumber = useSelector((state) => state.account.accountNumber) ?? '';
  const [hidden, setHidden] = React.useState(true);
  const { copied, copy } = useCopyToClipboard(accountNumber);
  const toggle = React.useCallback(() => setHidden((hidden) => !hidden), []);

  return (
    <StyledRow>
      <StyledLabel>{messages.pgettext('account-view', 'Account number')}</StyledLabel>
      <StyledLine>
        <StyledNumber $hidden={hidden} aria-hidden={hidden} data-testid="account-number">
          {hidden ? HIDDEN_NUMBER : formatAccountNumber(accountNumber)}
        </StyledNumber>
        <StyledIcons>
          <IconOnlyButton
            icon={hidden ? 'visibility' : 'visibility-off'}
            aria-label={
              hidden
                ? messages.pgettext('accessibility', 'Show account number')
                : messages.pgettext('accessibility', 'Hide account number')
            }
            onClick={toggle}
          />
          <IconOnlyButton
            icon={copied ? 'check' : 'content-copy'}
            aria-label={messages.pgettext('accessibility', 'Copy account number')}
            onClick={copy}
          />
        </StyledIcons>
        <StyledAnnouncement role="status">
          {copied && messages.gettext('Copied Mullvad account number to clipboard')}
        </StyledAnnouncement>
      </StyledLine>
    </StyledRow>
  );
}

function PaidUntilRow() {
  const expiry = useSelector((state) => state.account.expiry);
  const locale = useSelector((state) => state.userInterface.locale);
  const openAddTime = useOpenRoute(RoutePath.expired);
  const { text, outOfTime } = getPaidUntil(expiry, locale);

  return (
    <StyledRow>
      <StyledLabel>{messages.pgettext('account-view', 'Paid until')}</StyledLabel>
      <StyledLine>
        <StyledValue $color={outOfTime ? colors.nosePink : undefined} data-testid="paid-until">
          {text}
        </StyledValue>
        <StyledLink type="button" onClick={openAddTime}>
          {messages.gettext('Add time')}
        </StyledLink>
      </StyledLine>
    </StyledRow>
  );
}
