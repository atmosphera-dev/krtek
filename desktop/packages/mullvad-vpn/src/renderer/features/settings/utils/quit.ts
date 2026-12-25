import { ConnectionStatus } from '../../home/utils';

/** Whether quitting ends a connection, or an attempt to make one. */
export function quitDisconnects(mullvad: ConnectionStatus, wireGuardEnabled: boolean): boolean {
  return mullvad !== 'disconnected' || wireGuardEnabled;
}
