import { execFile } from 'child_process';

const MULLVAD_SERVICE = 'mullvad-daemon.service';
const KRTEK_SERVICE = 'krtek-daemon.service';

// Keep in sync with mullvad-daemon/src/mullvad_service.rs, which makes the daemon step back.
const RUNNING_STATES = ['active', 'activating', 'reloading', 'refreshing', 'deactivating'];

export function isRunningState(activeState: string): boolean {
  return RUNNING_STATES.includes(activeState.trim());
}

// Whether Mullvad's own app is running its service on this computer. Only asks systemd, never
// Mullvad.
export async function isMullvadRunning(): Promise<boolean> {
  return isRunningState(await getServiceState(MULLVAD_SERVICE));
}

// A service that has failed is not turned off, and one that is starting will be there soon.
export function isTurnedOffState(activeState: string): boolean {
  return activeState.trim() === 'inactive';
}

// Whether Krtek's own service was never turned on, or was stopped. Some packages leave that to the
// user.
export async function isKrtekTurnedOff(): Promise<boolean> {
  return isTurnedOffState(await getServiceState(KRTEK_SERVICE));
}

function getServiceState(service: string): Promise<string> {
  if (process.platform !== 'linux') {
    return Promise.resolve('');
  }

  return new Promise((resolve) => {
    // Exits with an error if the service isn't active, but still prints its state.
    execFile('systemctl', ['is-active', service], (_error, stdout) => resolve(stdout));
  });
}
