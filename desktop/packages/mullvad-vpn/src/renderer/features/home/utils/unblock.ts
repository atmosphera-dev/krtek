import { TunnelState } from '../../../../shared/daemon-rpc-types';
import { MullvadAccess } from '../../mullvad-access';

export type UnblockAction = 'turn-off-lockdown-mode' | 'disconnect';

// What lets traffic through again while the app blocks it. Only without an account, because then
// Mullvad can't be turned on instead. Undefined when nothing is blocked, or when blocking has failed.
export function getUnblockAction(
  tunnelState: TunnelState,
  access: MullvadAccess,
): UnblockAction | undefined {
  if (access !== 'logged-out') {
    return undefined;
  }

  switch (tunnelState.state) {
    case 'error':
      return tunnelState.details.blockingError ? undefined : 'disconnect';
    case 'disconnected':
      return tunnelState.lockedDown ? 'turn-off-lockdown-mode' : undefined;
    default:
      return undefined;
  }
}
