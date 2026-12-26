import { ConnectionStatus } from '../../home/utils';
import { PolicyCondition } from '../../private-networks/utils/policy';

/** Whether quitting ends a connection, or an attempt to make one. */
export function quitDisconnects(mullvad: ConnectionStatus, wireGuardEnabled: boolean): boolean {
  return mullvad !== 'disconnected' || wireGuardEnabled;
}

/**
 * Until the settings are known the app can't tell whether WireGuard has to be turned off. Without a
 * daemon they never will be, and there is nothing to wait for.
 */
export function canQuit(
  condition: PolicyCondition,
  connectedToDaemon: boolean,
  quitting: boolean,
): boolean {
  return !quitting && (condition !== 'loading' || !connectedToDaemon);
}
