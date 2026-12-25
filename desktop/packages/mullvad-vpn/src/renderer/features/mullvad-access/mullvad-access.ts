import { RoutePath } from '../../../shared/routes';
import { LoginState } from '../../redux/account/reducers';

// What the Mullvad account allows right now. It only decides what the Mullvad part of the app shows.
// It never decides which screen the app opens on, and never affects WireGuard.
export type MullvadAccess = 'logged-out' | 'device-removed' | 'out-of-time' | 'ready';

export function getMullvadAccess(loginState: LoginState): MullvadAccess {
  switch (loginState.type) {
    case 'none':
      return loginState.deviceRevoked ? 'device-removed' : 'logged-out';
    case 'logging in':
    case 'too many devices':
    case 'failed':
      return 'logged-out';
    case 'ok':
      return loginState.expiredState === 'expired' ? 'out-of-time' : 'ready';
  }
}

const loginRoutes: string[] = [RoutePath.login, RoutePath.tooManyDevices];
const addTimeRoutes: string[] = [RoutePath.expired, RoutePath.redeemVoucher];
const accountRoutes: string[] = [
  RoutePath.account,
  RoutePath.deleteAccount,
  RoutePath.manageDevices,
  RoutePath.timeAdded,
  RoutePath.setupFinished,
  ...addTimeRoutes,
];

// The next screen when the login state changes while a Mullvad account screen is open. Undefined
// means that the open screen stays, which is always the case for screens outside the account.
export function getNextAccountRoute(
  currentPath: string,
  loginState: LoginState,
): RoutePath | undefined {
  if (loginRoutes.includes(currentPath)) {
    return getNextLoginRoute(currentPath, loginState);
  } else if (addTimeRoutes.includes(currentPath) && loginState.type === 'ok') {
    return getNextAddTimeRoute(loginState);
  } else if (accountRoutes.includes(currentPath) && loginState.type !== 'ok') {
    // The account is gone, so there is nothing left to show on its screens.
    return RoutePath.main;
  } else {
    return undefined;
  }
}

function getNextLoginRoute(currentPath: string, loginState: LoginState): RoutePath | undefined {
  if (loginState.type === 'ok') {
    // A new account has to show its number before anything else.
    return loginState.method === 'new_account' ? RoutePath.expired : RoutePath.main;
  }

  const tooManyDevices =
    loginState.type === 'too many devices' ||
    (loginState.type === 'failed' && loginState.error === 'too-many-devices');
  const nextRoute = tooManyDevices ? RoutePath.tooManyDevices : RoutePath.login;

  return nextRoute === currentPath ? undefined : nextRoute;
}

function getNextAddTimeRoute(
  loginState: Extract<LoginState, { type: 'ok' }>,
): RoutePath | undefined {
  switch (loginState.expiredState) {
    case 'time_added':
      return RoutePath.timeAdded;
    // Time can also be added before it runs out. The account is read again every now and then, and
    // that must not take the user away from the page.
    case 'expired':
    case undefined:
      return undefined;
  }
}
