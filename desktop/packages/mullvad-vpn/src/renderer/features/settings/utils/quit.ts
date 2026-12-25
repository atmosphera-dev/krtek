import { ConnectionStatus } from '../../home/utils';
import { PolicyCondition } from '../../private-networks/utils/policy';

/** Whether quitting ends a connection, or an attempt to make one. */
export function quitDisconnects(mullvad: ConnectionStatus, wireGuardEnabled: boolean): boolean {
  return mullvad !== 'disconnected' || wireGuardEnabled;
}

/** Until the settings are known the app can't tell whether WireGuard has to be turned off. */
export function canQuit(condition: PolicyCondition, quitting: boolean): boolean {
  return condition !== 'loading' && !quitting;
}
