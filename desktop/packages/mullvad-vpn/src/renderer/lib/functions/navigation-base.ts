import { RoutePath } from '../../../shared/routes';

// The screen that the app opens on. A Mullvad login is not needed for it, see `getMullvadAccess`.
export function getNavigationBase(connectedToDaemon: boolean): RoutePath {
  return connectedToDaemon ? RoutePath.main : RoutePath.launch;
}

/**
 * Where to go when the screen that the app opens on has changed, or undefined to stay. A change that
 * waits for the daemon keeps its page (`keepingPage`), but never opens one.
 */
export function getBaseToOpen(
  previousBase: RoutePath,
  base: RoutePath,
  keepingPage: boolean,
): RoutePath | undefined {
  return base === previousBase || (keepingPage && base === RoutePath.launch) ? undefined : base;
}
