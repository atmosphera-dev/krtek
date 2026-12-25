import { execFile } from 'child_process';

const MULLVAD_SERVICE = 'mullvad-daemon.service';

// Keep in sync with mullvad-daemon/src/mullvad_service.rs, which makes the daemon step back.
const RUNNING_STATES = ['active', 'activating', 'reloading', 'refreshing', 'deactivating'];

export function isRunningState(activeState: string): boolean {
  return RUNNING_STATES.includes(activeState.trim());
}

// Whether Mullvad's own app is running its service on this computer. Only asks systemd, never
// Mullvad.
export function isMullvadRunning(): Promise<boolean> {
  if (process.platform !== 'linux') {
    return Promise.resolve(false);
  }

  return new Promise((resolve) => {
    // Exits with an error if the service isn't active, but still prints its state.
    execFile('systemctl', ['is-active', MULLVAD_SERVICE], (_error, stdout) =>
      resolve(isRunningState(stdout)),
    );
  });
}
