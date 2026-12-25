import { useAppContext } from '../../../context';
import { useExclusiveTask } from '../../../lib/hooks';
import { useHomeState } from '../../home';
import { useWireGuardTunnel } from '../../private-networks/hooks';
import { quitDisconnects } from '../utils/quit';

/** "Disconnect & quit" turns off both connections. The daemon would keep WireGuard on by itself. */
export function useQuit() {
  const { quit: quitApp } = useAppContext();
  const { mullvad } = useHomeState();
  const { tunnel, setEnabled, errorText } = useWireGuardTunnel();
  const wireGuardEnabled = tunnel?.enabled ?? false;

  const [quit, quitting] = useExclusiveTask(async () => {
    // Without this the button would have promised something that didn't happen.
    if (wireGuardEnabled && !(await setEnabled(false))) {
      return;
    }
    quitApp('gui-quit-button');
  });

  return { disconnects: quitDisconnects(mullvad, wireGuardEnabled), quit, quitting, errorText };
}
