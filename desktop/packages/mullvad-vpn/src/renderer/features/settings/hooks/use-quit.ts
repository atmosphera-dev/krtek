import { useAppContext } from '../../../context';
import { useExclusiveTask } from '../../../lib/hooks';
import { useHomeState } from '../../home';
import { useWireGuardTunnel } from '../../private-networks/hooks';
import { canChangePolicy } from '../../private-networks/utils/policy';
import { canQuit, quitDisconnects } from '../utils/quit';

/** "Disconnect & quit" turns off both connections. The daemon would keep WireGuard on by itself. */
export function useQuit() {
  const { quit: quitApp } = useAppContext();
  const { known: connectedToDaemon, mullvad } = useHomeState();
  const { tunnel, condition, setEnabled, errorText } = useWireGuardTunnel();
  // Without a daemon, or with settings that the app can't read or change, WireGuard stays as it is,
  // and then the button must not promise anything else.
  const wireGuardEnabled =
    connectedToDaemon && canChangePolicy(condition) && (tunnel?.enabled ?? false);

  const [quit, quitting] = useExclusiveTask(async () => {
    // Without this the button would have promised something that didn't happen.
    if (wireGuardEnabled && !(await setEnabled(false))) {
      return;
    }
    quitApp('gui-quit-button');
  });

  return {
    disconnects: quitDisconnects(mullvad, wireGuardEnabled),
    quit,
    canQuit: canQuit(condition, connectedToDaemon, quitting),
    errorText,
  };
}
