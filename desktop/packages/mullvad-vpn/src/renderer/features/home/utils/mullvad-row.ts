import { MullvadAccess } from '../../mullvad-access';
import { ConnectionStatus } from './connection-status';

export type MullvadSwitchAction = 'connect' | 'disconnect' | 'cancel' | 'dismiss';

export interface MullvadSwitch {
  checked: boolean;
  // Undefined when the switch can't be used.
  action?: MullvadSwitchAction;
}

export type MullvadRowStatus = ConnectionStatus | 'out-of-time' | 'device-removed';

export type LocationRowKind = 'log-in' | 'location';

// Android's `mullvadToggle`, with the account taken into account: connecting needs one, but whatever
// is on can always be switched off.
export function getMullvadSwitch(status: ConnectionStatus, access: MullvadAccess): MullvadSwitch {
  switch (status) {
    case 'connected':
    case 'blocked':
    case 'blocking':
    case 'disconnecting':
      return { checked: true, action: 'disconnect' };
    case 'connecting':
      return { checked: true, action: 'cancel' };
    case 'error':
      return { checked: true, action: 'dismiss' };
    case 'disconnected':
      return { checked: false, action: access === 'ready' ? 'connect' : undefined };
    default:
      return { checked: false };
  }
}

// The line under "Mullvad". The account is only the reason while Mullvad is off.
export function getMullvadRowStatus(
  status: ConnectionStatus,
  access: MullvadAccess,
): MullvadRowStatus {
  if (status === 'disconnected' && (access === 'out-of-time' || access === 'device-removed')) {
    return access;
  }
  return status;
}

// "Log in" only takes the place of the location after the user logged out. A device that was removed
// from elsewhere keeps the location, because that can happen just before a click.
export function getLocationRowKind(access: MullvadAccess): LocationRowKind {
  return access === 'logged-out' ? 'log-in' : 'location';
}

export function isLocationRowEnabled(access: MullvadAccess): boolean {
  return access === 'ready' || access === 'logged-out';
}

// Whether Reconnect, Active features and Connection details have something to act on.
export function hasLiveConnection(status: ConnectionStatus): boolean {
  return status === 'connected' || status === 'connecting';
}
