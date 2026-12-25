import { TunnelState } from '../../../../shared/daemon-rpc-types';

// Whether the app keeps traffic from leaving. Not the case when blocking it has failed.
export function isBlockingInternet(tunnelState: TunnelState): boolean {
  switch (tunnelState.state) {
    case 'error':
      return !tunnelState.details.blockingError;
    case 'disconnected':
      return tunnelState.lockedDown;
    default:
      return false;
  }
}
