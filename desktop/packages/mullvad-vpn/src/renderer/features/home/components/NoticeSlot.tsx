import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { InAppNotification } from '../../../../shared/notifications';
import { RoutePath } from '../../../../shared/routes';
import {
  NotificationActionWrapper,
  useInAppNotification,
} from '../../../components/NotificationArea';
import { NotificationIndicator } from '../../../components/NotificationBanner';
import { NotificationSubtitle } from '../../../components/NotificationSubtitle';
import { useAppContext } from '../../../context';
import { colors, krtekType } from '../../../lib/foundations';
import { useHistory } from '../../../lib/history';
import { useExclusiveTask } from '../../../lib/hooks/use-exclusive-task';
import { MaterialIcon } from '../../../lib/krtek';
import { useWireGuard } from '../../wireguard';
import { useHomeState } from '../hooks';
import { getNotice, getTrafficNoteLabel, wireGuardName } from '../utils';
import { NoticeBox, noticeTextStyles } from './NoticeBox';

// The space is always there, so nothing moves when a notice comes or goes. The heights leave room
// for the longest notice, and longer texts are cut.
const StyledSlot = styled.div({
  flex: 'none',
  width: '100%',
  height: 'var(--shell-notice-height)',
  paddingTop: 'var(--shell-notice-padding)',
  overflow: 'hidden',
});

const noteStyles = {
  ...noticeTextStyles,
  textAlign: 'center',
  WebkitLineClamp: 7,
} as const;

const StyledNote = styled.span(krtekType.text, noteStyles);

const StyledBlockedReason = styled(NotificationSubtitle)(krtekType.text, noteStyles, {
  WebkitLineClamp: 6,
});

const StyledBlockedAction = styled.div({
  display: 'flex',
  justifyContent: 'center',
  marginTop: '4px',
});

const StyledNotificationText = styled(NotificationSubtitle)({
  font: 'inherit',
  color: 'inherit',
});

const StyledIndicator = styled(NotificationIndicator)({
  margin: '5px',
});

const blockIcon = <MaterialIcon name="block" size={20} color={colors.nosePink} />;

const indicatorBorders = {
  success: colors.edge,
  warning: colors.edge,
  error: colors.nosePinkAlpha30,
};

export function NoticeSlot() {
  return (
    <StyledSlot role="status" aria-live="polite" data-testid="notice-slot">
      <Notice />
    </StyledSlot>
  );
}

function Notice() {
  const { known, mullvad, access, trafficNote } = useHomeState();
  const { problemText: wireGuardProblem } = useWireGuard();
  const [isDialogOpen, setIsDialogOpen] = React.useState(false);
  const closeDialog = React.useCallback(() => setIsDialogOpen(false), []);
  const notification = useInAppNotification(closeDialog);

  const notice = getNotice({
    known,
    mullvad,
    access,
    trafficNote,
    wireGuardProblem,
    hasNotification: notification !== undefined,
  });

  const notificationAction = notification?.action && (
    <NotificationActionWrapper
      action={notification.action}
      isModalOpen={isDialogOpen}
      setIsModalOpen={setIsDialogOpen}
    />
  );

  switch (notice?.type) {
    case 'wireguard-problem':
      return (
        <NoticeBox icon={blockIcon} title={wireGuardName} titleTestId="title">
          {notice.text}
        </NoticeBox>
      );
    case 'device-removed':
      return <DeviceRemovedNotice unblocks={notice.unblocks} />;
    case 'out-of-time':
      return <OutOfTimeNotice />;
    case 'connecting':
      return <ConnectingNotice />;
    case 'blocked':
      return (
        <>
          <StyledBlockedReason
            subtitle={notification?.subtitle}
            data-testid="notificationSubTitle"
          />
          {notificationAction && <StyledBlockedAction>{notificationAction}</StyledBlockedAction>}
        </>
      );
    case 'notification':
      return (
        notification && (
          <NotificationNotice notification={notification} action={notificationAction} />
        )
      );
    case 'traffic-note':
      return <StyledNote data-testid="traffic-note">{getTrafficNoteLabel(notice.note)}</StyledNote>;
    case undefined:
      return null;
  }
}

function DeviceRemovedNotice({ unblocks }: { unblocks: boolean }) {
  const history = useHistory();
  const { leaveRevokedDevice } = useAppContext();

  const [goToLogin, leaving] = useExclusiveTask(async () => {
    await leaveRevokedDevice();
    history.push(RoutePath.login);
  });

  return (
    <NoticeBox
      icon={blockIcon}
      title={messages.pgettext('device-management', 'Device is inactive')}
      titleTestId="title"
      // Both sentences have to fit, because the second one is a warning.
      maxLines={unblocks ? 5 : 4}
      action={{
        // TRANSLATORS: Button label for navigating to login.
        label: messages.pgettext('device-management', 'Go to login'),
        onClick: goToLogin,
        disabled: leaving,
      }}>
      {messages.pgettext(
        'device-management',
        'You have removed this device. To connect again, you will need to log back in.',
      )}
      {unblocks && ' '}
      {unblocks &&
        messages.pgettext(
          'device-management',
          'Going to login will unblock the Internet on this device.',
        )}
    </NoticeBox>
  );
}

function OutOfTimeNotice() {
  const history = useHistory();
  const addTime = React.useCallback(() => history.push(RoutePath.expired), [history]);

  return (
    <NoticeBox
      icon={blockIcon}
      title={messages.pgettext('connect-view', 'Out of time')}
      titleTestId="title"
      action={{ label: messages.gettext('Add time'), onClick: addTime }}>
      {messages.pgettext('connect-view', 'You have no more VPN time left on this account.')}{' '}
      {messages.pgettext('connect-view', 'Either buy credit on our website or redeem a voucher.')}
    </NoticeBox>
  );
}

function ConnectingNotice() {
  return (
    <NoticeBox
      icon={blockIcon}
      // TRANSLATORS: Title of the notice that is shown while Mullvad connects.
      title={messages.pgettext('home-view', 'Internet blocked while connecting')}
      titleTestId="notificationTitle"
      inProgress>
      {
        // TRANSLATORS: Text of the notice that is shown while Mullvad connects.
        messages.pgettext('home-view', 'Internet traffic waits until Mullvad is up.')
      }
    </NoticeBox>
  );
}

interface NotificationNoticeProps {
  notification: InAppNotification;
  action: React.ReactNode;
}

function NotificationNotice({ notification, action }: NotificationNoticeProps) {
  return (
    <NoticeBox
      icon={<StyledIndicator $type={notification.indicator} data-testid="notificationIndicator" />}
      borderColor={notification.indicator ? indicatorBorders[notification.indicator] : colors.edge}
      title={notification.title}
      titleTestId="notificationTitle"
      titleMaxLines={2}
      maxLines={5}
      sideAction={action}>
      {notification.subtitle && (
        <StyledNotificationText
          subtitle={notification.subtitle}
          data-testid="notificationSubTitle"
        />
      )}
    </NoticeBox>
  );
}
