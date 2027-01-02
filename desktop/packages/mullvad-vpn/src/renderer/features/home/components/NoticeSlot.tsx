import React from 'react';
import styled from 'styled-components';

import { messages } from '../../../../shared/gettext';
import { InAppNotification } from '../../../../shared/notifications';
import { RoutePath } from '../../../../shared/routes';
import {
  NotificationActionWrapper,
  useInAppNotification,
} from '../../../components/NotificationArea';
import {
  NOTIFICATION_AREA_ID,
  NotificationIndicator,
} from '../../../components/NotificationBanner';
import { NotificationSubtitle } from '../../../components/NotificationSubtitle';
import { colors, krtekType } from '../../../lib/foundations';
import { useExclusiveTask } from '../../../lib/hooks/use-exclusive-task';
import { MaterialIcon, TextButton } from '../../../lib/krtek';
import { addTimeRoutes, useLeaveRemovedDevice } from '../../mullvad-access';
import { unprotectedText } from '../../private-networks/utils/texts';
import { useOpenFromShell } from '../../shell/hooks';
import { useWireGuard } from '../../wireguard';
import { NoticeAction, useHomeState, useUnblock } from '../hooks';
import { useMullvadAction } from '../MullvadActionContext';
import { getNotice, getTrafficNoteLabel, mullvadName, wireGuardName } from '../utils';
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

const StyledNoteActions = styled.div({
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  gap: '16px',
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
  const { known, mullvad, access, unprotected, trafficNote } = useHomeState();
  const { problemText: wireGuardProblem } = useWireGuard();
  const { problemText: mullvadProblem } = useMullvadAction();
  const [isDialogOpen, setIsDialogOpen] = React.useState(false);
  const closeDialog = React.useCallback(() => setIsDialogOpen(false), []);
  const notification = useInAppNotification(closeDialog);
  const unblock = useUnblock();

  const notice = getNotice({
    known,
    mullvad,
    access,
    trafficNote,
    unprotected,
    mullvadProblem,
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
    case 'ranges-unprotected':
      return (
        <NoticeBox
          icon={blockIcon}
          // TRANSLATORS: Title of the notice about private addresses that should be blocked.
          title={messages.pgettext('home-view', 'Private ranges are not protected')}
          titleTestId="notificationTitle"
          maxLines={5}
          action={unblock}>
          {unprotectedText()}
        </NoticeBox>
      );
    case 'mullvad-problem':
    case 'wireguard-problem':
      return (
        <NoticeBox
          icon={blockIcon}
          title={notice.type === 'mullvad-problem' ? mullvadName : wireGuardName}
          titleTestId="title"
          action={unblock}>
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
            id={NOTIFICATION_AREA_ID}
            subtitle={notification?.subtitle}
            data-testid="notificationSubTitle"
          />
          <NoteActions unblock={unblock}>{notificationAction}</NoteActions>
        </>
      );
    case 'notification':
      return (
        notification && (
          <NotificationNotice
            notification={notification}
            sideAction={notificationAction}
            action={unblock}
          />
        )
      );
    case 'traffic-note':
      return (
        <>
          <StyledNote data-testid="traffic-note">{getTrafficNoteLabel(notice.note)}</StyledNote>
          <NoteActions unblock={unblock} />
        </>
      );
    case undefined:
      return null;
  }
}

// The buttons below a note that has no box.
function NoteActions({ unblock, children }: React.PropsWithChildren<{ unblock?: NoticeAction }>) {
  if (!unblock && !children) {
    return null;
  }

  return (
    <StyledNoteActions>
      {children}
      {unblock && (
        <TextButton type="button" onClick={unblock.onClick} disabled={unblock.disabled}>
          {unblock.label}
        </TextButton>
      )}
    </StyledNoteActions>
  );
}

function DeviceRemovedNotice({ unblocks }: { unblocks: boolean }) {
  const [goToLogin, leaving] = useExclusiveTask(useLeaveRemovedDevice());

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
  const addTime = useOpenFromShell(RoutePath.expired, addTimeRoutes);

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
  sideAction: React.ReactNode;
  action?: NoticeAction;
}

function NotificationNotice({ notification, sideAction, action }: NotificationNoticeProps) {
  return (
    <NoticeBox
      icon={<StyledIndicator $type={notification.indicator} data-testid="notificationIndicator" />}
      borderColor={notification.indicator ? indicatorBorders[notification.indicator] : colors.edge}
      title={notification.title}
      titleTestId="notificationTitle"
      // With a button there is a line less.
      titleMaxLines={action ? 1 : 2}
      maxLines={5}
      sideAction={sideAction}
      action={action}>
      {notification.subtitle && (
        <StyledNotificationText
          subtitle={notification.subtitle}
          data-testid="notificationSubTitle"
        />
      )}
    </NoticeBox>
  );
}
