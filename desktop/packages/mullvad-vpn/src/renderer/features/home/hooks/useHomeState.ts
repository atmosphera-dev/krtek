import { useSelector } from '../../../redux/store';
import { getMullvadAccess, MullvadAccess } from '../../mullvad-access';
import { useRangesUnprotected } from '../../private-networks/hooks';
import { useWireGuard } from '../../wireguard';
import {
  ConnectionStatus,
  getMullvadStatus,
  getTrafficNote,
  getWireGuardStatus,
  TrafficNote,
} from '../utils';

export interface HomeState {
  // False until the daemon has answered. Then nothing is known about either connection.
  known: boolean;
  mullvad: ConnectionStatus;
  wireGuard: ConnectionStatus;
  access: MullvadAccess;
  // Traffic to WireGuard and local ranges can go out directly, although it should not.
  unprotected: boolean;
  trafficNote?: TrafficNote;
}

export function useHomeState(): HomeState {
  const known = useSelector((state) => state.userInterface.connectedToDaemon);
  const tunnelState = useSelector((state) => state.connection.status);
  const access = useSelector((state) => getMullvadAccess(state.account.status));
  const lockdownMode = useSelector((state) => state.settings.lockdownMode);
  const unprotected = useRangesUnprotected();
  const { wireGuard: summary } = useWireGuard();

  const mullvad = getMullvadStatus(tunnelState);
  const wireGuard = getWireGuardStatus(
    summary.tunnel?.enabled ?? false,
    summary.carrier,
    unprotected,
  );

  return {
    known,
    mullvad,
    wireGuard,
    access,
    unprotected,
    trafficNote: getTrafficNote(mullvad, wireGuard, lockdownMode),
  };
}
