import { TunnelState } from '../../../../shared/daemon-rpc-types';

// Port of Android's MainConnectionStatus.kt. Keep the two in step: the same input has to give the
// same status, headline, names and note on every platform.

export type ConnectionStatus =
  | 'connected'
  | 'connecting'
  | 'disconnected'
  | 'disconnecting'
  | 'blocking'
  | 'blocked'
  | 'error'
  | 'waiting-for-mullvad'
  | 'waiting-for-network'
  | 'paused'
  | 'unprotected';

export type WireGuardCarrierState =
  | 'inactive'
  | 'connecting'
  | 'connected'
  | 'keys-unavailable'
  | 'failed'
  | 'waiting-for-mullvad'
  | 'waiting-for-network'
  | 'paused';

export type ConnectionNames = 'mullvad' | 'wireguard' | 'mullvad-and-wireguard';

export type TrafficNote = 'direct' | 'lockdown';

export type ConnectionTone = 'positive' | 'neutral' | 'muted' | 'paused' | 'negative';

export function getMullvadStatus(tunnelState: TunnelState): ConnectionStatus {
  switch (tunnelState.state) {
    case 'connected':
    case 'connecting':
    case 'disconnected':
      return tunnelState.state;
    case 'disconnecting':
      switch (tunnelState.details) {
        case 'nothing':
          return 'disconnecting';
        case 'block':
          return 'blocking';
        case 'reconnect':
          return 'connecting';
      }
      break;
    case 'error':
      return tunnelState.details.blockingError ? 'error' : 'blocked';
  }
}

export function getWireGuardStatus(
  enabled: boolean,
  carrier: WireGuardCarrierState | undefined,
  unprotected = false,
): ConnectionStatus {
  // A tunnel that was just switched off can still report its last carrier state.
  if (!enabled) {
    return 'disconnected';
  } else if (unprotected) {
    return 'unprotected';
  }

  switch (carrier) {
    case 'connected':
    case 'connecting':
    case 'waiting-for-mullvad':
    case 'waiting-for-network':
    case 'paused':
      return carrier;
    case 'failed':
    case 'keys-unavailable':
      return 'error';
    case 'inactive':
    case undefined:
      return 'disconnected';
  }
}

// `unprotected` also counts while WireGuard is off, but not while Mullvad holds the ranges.
export function getHeadline(
  mullvad: ConnectionStatus,
  wireGuard: ConnectionStatus,
  unprotected = false,
): ConnectionStatus {
  if (unprotected && mullvad === 'disconnected') {
    return 'unprotected';
  } else if (mullvad === 'blocked') {
    return mullvad;
  } else if (mullvad === 'connecting' || wireGuard === 'connecting') {
    return 'connecting';
  } else if (mullvad === 'connected' || wireGuard === 'connected') {
    return 'connected';
  } else if (mullvad === 'disconnected' && isNeutralWait(wireGuard)) {
    return wireGuard;
  } else {
    return mullvad;
  }
}

// Which connections the headline is about. Undefined when it is about neither.
export function getConnectionNames(
  mullvad: ConnectionStatus,
  wireGuard: ConnectionStatus,
): ConnectionNames | undefined {
  const named = getNamedStatus(mullvad, wireGuard);

  if (mullvad === named && wireGuard === named) {
    return 'mullvad-and-wireguard';
  } else if (mullvad === named) {
    return 'mullvad';
  } else if (wireGuard === named) {
    return 'wireguard';
  } else if (mullvad === 'disconnected' && isNeutralWait(wireGuard)) {
    return 'wireguard';
  } else {
    return undefined;
  }
}

// What happens to all other traffic while only WireGuard is connected. Undefined lockdown means that
// the setting isn't known yet, and then nothing is claimed.
export function getTrafficNote(
  mullvad: ConnectionStatus,
  wireGuard: ConnectionStatus,
  lockdown: boolean | undefined,
): TrafficNote | undefined {
  if (mullvad !== 'disconnected' || wireGuard !== 'connected' || lockdown === undefined) {
    return undefined;
  }
  return lockdown ? 'lockdown' : 'direct';
}

export function getStatusTone(status: ConnectionStatus): ConnectionTone {
  switch (status) {
    case 'connected':
      return 'positive';
    case 'connecting':
      return 'neutral';
    case 'waiting-for-network':
      return 'muted';
    case 'paused':
      return 'paused';
    default:
      return 'negative';
  }
}

function getNamedStatus(mullvad: ConnectionStatus, wireGuard: ConnectionStatus): ConnectionStatus {
  if (mullvad === 'blocked') {
    return 'blocked';
  } else if (mullvad === 'connecting' || wireGuard === 'connecting') {
    return 'connecting';
  } else {
    return 'connected';
  }
}

function isNeutralWait(status: ConnectionStatus): boolean {
  return status === 'paused' || status === 'waiting-for-network';
}
