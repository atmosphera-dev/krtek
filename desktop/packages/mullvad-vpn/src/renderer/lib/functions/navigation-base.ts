import { RoutePath } from '../../../shared/routes';

// The screen that the app opens on. A Mullvad login is not needed for it, see `getMullvadAccess`.
export function getNavigationBase(connectedToDaemon: boolean): RoutePath {
  return connectedToDaemon ? RoutePath.main : RoutePath.launch;
}
