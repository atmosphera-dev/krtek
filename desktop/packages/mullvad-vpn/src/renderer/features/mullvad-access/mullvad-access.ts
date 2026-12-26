import { matchPath } from 'react-router';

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

export const loginRoutes: readonly string[] = [RoutePath.login, RoutePath.tooManyDevices];
export const addTimeRoutes: readonly string[] = [RoutePath.expired, RoutePath.redeemVoucher];
const accountRoutes: readonly string[] = [
  RoutePath.account,
  RoutePath.deleteAccount,
  RoutePath.manageDevices,
  RoutePath.voucherSuccess,
  RoutePath.timeAdded,
  RoutePath.setupFinished,
  ...addTimeRoutes,
];

// The next screen when the login state changes while a Mullvad account screen is open. Undefined
// means that the open screen stays, which is always the case for screens outside the account.
export function getNextAccountRoute(
  currentPath: string,
  loginState: LoginState,
  previousLoginState?: LoginState,
): RoutePath | undefined {
  if (addTimeRoutes.includes(currentPath) && loginState.type === 'ok') {
    return getNextAddTimeRoute(loginState);
  } else if (currentPath === RoutePath.main && isNewAccount(loginState, previousLoginState)) {
    // The user went back while the account was being created, and still has to save its number.
    return getRouteAfterLogin(loginState);
  } else {
    return getRedirect(currentPath, loginState);
  }
}

// The screen to show instead of one that the login state has nothing for. This also covers screens
// that are still in the history from before.
export function getRedirect(currentPath: string, loginState: LoginState): RoutePath | undefined {
  if (loginRoutes.includes(currentPath)) {
    return loginState.type === 'ok'
      ? getRouteAfterLogin(loginState)
      : getLoginRedirect(currentPath, loginState);
  } else if (loginState.type === 'ok') {
    return undefined;
  } else if (isAccountRoute(currentPath)) {
    // The account is gone, so there is nothing left to show on its screens.
    return RoutePath.main;
  } else {
    return undefined;
  }
}

type LoggedInState = Extract<LoginState, { type: 'ok' }>;

// Whether a screen shows something of the account that is logged in.
export function isAccountRoute(currentPath: string): boolean {
  // Some of the routes have parameters.
  return accountRoutes.some((path) => matchPath(currentPath, { path, exact: true }) !== null);
}

function isNewAccount(
  loginState: LoginState,
  previousLoginState?: LoginState,
): loginState is LoggedInState {
  return (
    loginState.type === 'ok' &&
    loginState.method === 'new_account' &&
    previousLoginState?.type === 'logging in'
  );
}

function getRouteAfterLogin({ method }: LoggedInState): RoutePath {
  // A new account has to show its number before anything else.
  return method === 'new_account' ? RoutePath.expired : RoutePath.main;
}

function getLoginRedirect(currentPath: string, loginState: LoginState): RoutePath | undefined {
  const tooManyDevices =
    loginState.type === 'too many devices' ||
    (loginState.type === 'failed' && loginState.error === 'too-many-devices');
  const nextRoute = tooManyDevices ? RoutePath.tooManyDevices : RoutePath.login;

  return nextRoute === currentPath ? undefined : nextRoute;
}

function getNextAddTimeRoute({ expiredState }: LoggedInState): RoutePath | undefined {
  switch (expiredState) {
    case 'time_added':
      return RoutePath.timeAdded;
    // Time can also be added before it runs out. The account is read again every now and then, and
    // that must not take the user away from the page.
    case 'expired':
    case undefined:
      return undefined;
  }
}
