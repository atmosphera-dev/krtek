import { messages } from '../../../../shared/gettext';
import { useAppContext } from '../../../context';
import { useExclusiveTask } from '../../../lib/hooks/use-exclusive-task';
import { useSelector } from '../../../redux/store';
import { getMullvadAccess } from '../../mullvad-access';
import { getUnblockAction } from '../utils';

export interface NoticeAction {
  label: string;
  onClick: () => void;
  disabled?: boolean;
}

// The button for a notice about blocked internet, when the user needs it to get out of that.
export function useUnblock(): NoticeAction | undefined {
  const { setLockdownMode, disconnectTunnel } = useAppContext();
  const action = useSelector((state) =>
    getUnblockAction(state.connection.status, getMullvadAccess(state.account.status)),
  );

  const [unblock, unblocking] = useExclusiveTask(async () => {
    if (action === 'turn-off-lockdown-mode') {
      await setLockdownMode(false);
    } else if (action === 'disconnect') {
      await disconnectTunnel('gui-login-unblock');
    }
  });

  return action && { label: messages.gettext('Unblock'), onClick: unblock, disabled: unblocking };
}
