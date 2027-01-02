import { execFile } from 'child_process';

const SERVICE = 'krtek-daemon.service';

// A service that has failed is not turned off, and one that is starting will be there soon.
export function isTurnedOffState(activeState: string): boolean {
  return activeState.trim() === 'inactive';
}

// Whether Krtek's service was never turned on, or was stopped. Some packages leave that to the user.
export async function isServiceTurnedOff(): Promise<boolean> {
  return isTurnedOffState(await getServiceState());
}

function getServiceState(): Promise<string> {
  if (process.platform !== 'linux') {
    return Promise.resolve('');
  }

  return new Promise((resolve) => {
    // Exits with an error if the service isn't active, but still prints its state.
    execFile('systemctl', ['is-active', SERVICE], (_error, stdout) => resolve(stdout));
  });
}
