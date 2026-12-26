import { useSelector } from '../../../redux/store';
import { getMullvadAccess, MullvadAccess } from '../../mullvad-access';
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
  trafficNote?: TrafficNote;
}

export function useHomeState(): HomeState {
  const known = useSelector((state) => state.userInterface.connectedToDaemon);
  const tunnelState = useSelector((state) => state.connection.status);
  const access = useSelector((state) => getMullvadAccess(state.account.status));
  const lockdownMode = useSelector((state) => state.settings.lockdownMode);
  const { wireGuard: summary } = useWireGuard();

  const mullvad = getMullvadStatus(tunnelState);
  const wireGuard = getWireGuardStatus(summary.tunnel?.enabled ?? false, summary.carrier);

  return {
    known,
    mullvad,
    wireGuard,
    access,
    trafficNote: getTrafficNote(mullvad, wireGuard, lockdownMode),
  };
}
