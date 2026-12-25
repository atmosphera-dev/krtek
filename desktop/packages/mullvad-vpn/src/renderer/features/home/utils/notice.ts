import { MullvadAccess } from '../../mullvad-access';
import { ConnectionStatus, TrafficNote } from './connection-status';

export type Notice =
  | { type: 'wireguard-problem'; text: string }
  | { type: 'device-removed'; unblocks: boolean }
  | { type: 'out-of-time' }
  | { type: 'connecting' }
  | { type: 'blocked' }
  | { type: 'notification' }
  | { type: 'traffic-note'; note: TrafficNote };

interface NoticeInput {
  // Whether the daemon has told what the state is.
  known: boolean;
  mullvad: ConnectionStatus;
  access: MullvadAccess;
  trafficNote?: TrafficNote;
  // Why the last change to WireGuard was not saved.
  wireGuardProblem?: string;
  // Whether one of the app's own notifications wants to be shown.
  hasNotification: boolean;
}

// There is one place for notices, so only the most important one is shown. First the answer to what
// the user just did, which goes away again. Then what stops Mullvad from working, then what is
// blocked right now, then everything else.
export function getNotice({
  known,
  mullvad,
  access,
  trafficNote,
  wireGuardProblem,
  hasNotification,
}: NoticeInput): Notice | undefined {
  if (!known) {
    return undefined;
  } else if (wireGuardProblem) {
    return { type: 'wireguard-problem', text: wireGuardProblem };
  } else if (access === 'device-removed') {
    return { type: 'device-removed', unblocks: mullvad !== 'disconnected' };
  } else if (access === 'out-of-time') {
    return { type: 'out-of-time' };
  } else if (mullvad === 'connecting') {
    return { type: 'connecting' };
  } else if (mullvad === 'blocked') {
    return { type: 'blocked' };
  } else if (trafficNote === 'lockdown') {
    return { type: 'traffic-note', note: trafficNote };
  } else if (hasNotification) {
    return { type: 'notification' };
  } else if (trafficNote) {
    return { type: 'traffic-note', note: trafficNote };
  } else {
    return undefined;
  }
}
