import { describe, expect, it } from 'vitest';

import {
  getMullvadAccess,
  getNextAccountRoute,
  getRedirect,
  isAccountRoute,
} from '../../src/renderer/features/mullvad-access/mullvad-access';
import { getBaseToOpen, getNavigationBase } from '../../src/renderer/lib/functions/navigation-base';
import { LoginState } from '../../src/renderer/redux/account/reducers';
import { RoutePath } from '../../src/shared/routes';

const loggedOut: LoginState = { type: 'none', deviceRevoked: false };
const revoked: LoginState = { type: 'none', deviceRevoked: true };
const loggingIn: LoginState = { type: 'logging in', method: 'existing_account' };
const tooManyDevices: LoginState = { type: 'too many devices', method: 'existing_account' };
const failedTooManyDevices: LoginState = {
  type: 'failed',
  method: 'existing_account',
  error: 'too-many-devices',
};
const failed: LoginState = {
  type: 'failed',
  method: 'existing_account',
  error: 'invalid-account',
};
const loggedIn: LoginState = { type: 'ok', method: 'existing_account', newDeviceBanner: false };
const expired: LoginState = { ...loggedIn, expiredState: 'expired' };
const timeAdded: LoginState = { ...loggedIn, expiredState: 'time_added' };
const newAccount: LoginState = { ...expired, method: 'new_account' };

const allStates = [
  loggedOut,
  revoked,
  loggingIn,
  tooManyDevices,
  failedTooManyDevices,
  failed,
  loggedIn,
  expired,
  timeAdded,
  newAccount,
];

describe('Navigation base', () => {
  it('should only depend on the connection to the daemon', () => {
    expect(getNavigationBase(true)).toBe(RoutePath.main);
    expect(getNavigationBase(false)).toBe(RoutePath.launch);
  });

  it('should be opened when it changes, but not over a page that is kept', () => {
    const { main, launch } = RoutePath;
    expect(getBaseToOpen(main, launch, false)).toBe(launch);
    expect(getBaseToOpen(launch, main, false)).toBe(main);
    expect(getBaseToOpen(main, launch, true)).toBeUndefined();
    // Nothing is kept on the launch screen, and the daemon being back always counts.
    expect(getBaseToOpen(launch, launch, true)).toBeUndefined();
    expect(getBaseToOpen(launch, main, true)).toBe(main);
    expect(getBaseToOpen(main, main, true)).toBeUndefined();
  });
});

describe('Mullvad access', () => {
  it('should follow the login state', () => {
    expect(getMullvadAccess(loggedOut)).toBe('logged-out');
    expect(getMullvadAccess(loggingIn)).toBe('logged-out');
    expect(getMullvadAccess(tooManyDevices)).toBe('logged-out');
    expect(getMullvadAccess(failed)).toBe('logged-out');
    expect(getMullvadAccess(revoked)).toBe('device-removed');
    expect(getMullvadAccess(expired)).toBe('out-of-time');
    expect(getMullvadAccess(newAccount)).toBe('out-of-time');
    expect(getMullvadAccess(timeAdded)).toBe('ready');
    expect(getMullvadAccess(loggedIn)).toBe('ready');
  });
});

describe('Account navigation', () => {
  it('should never leave a screen that is not about the account', () => {
    const otherRoutes = Object.values(RoutePath).filter(
      (route) =>
        !(
          [
            RoutePath.login,
            RoutePath.tooManyDevices,
            RoutePath.expired,
            RoutePath.redeemVoucher,
            RoutePath.voucherSuccess,
            RoutePath.timeAdded,
            RoutePath.setupFinished,
            RoutePath.account,
            RoutePath.deleteAccount,
            RoutePath.manageDevices,
          ] as RoutePath[]
        ).includes(route),
    );

    for (const route of otherRoutes) {
      for (const loginState of allStates) {
        expect(getNextAccountRoute(route, loginState), route).toBeUndefined();
      }
    }
  });

  it('should know which screens belong to an account', () => {
    expect(isAccountRoute(RoutePath.account)).toBe(true);
    expect(isAccountRoute('/main/voucher/success/2027-01-01T00:00:00.000Z/2592000')).toBe(true);
    expect(isAccountRoute(RoutePath.main)).toBe(false);
    expect(isAccountRoute(RoutePath.settings)).toBe(false);
  });

  it('should go back to the main screen after logging in', () => {
    expect(getNextAccountRoute(RoutePath.login, loggedIn)).toBe(RoutePath.main);
    expect(getNextAccountRoute(RoutePath.tooManyDevices, loggedIn)).toBe(RoutePath.main);
    expect(getNextAccountRoute(RoutePath.login, expired)).toBe(RoutePath.main);
  });

  it('should show the number of a new account', () => {
    expect(getNextAccountRoute(RoutePath.login, newAccount)).toBe(RoutePath.expired);
  });

  it('should show the number of a new account after going back while it was created', () => {
    const creating: LoginState = { type: 'logging in', method: 'new_account' };

    expect(getNextAccountRoute(RoutePath.main, newAccount, creating)).toBe(RoutePath.expired);
    expect(getNextAccountRoute(RoutePath.main, newAccount, newAccount)).toBeUndefined();
    expect(getNextAccountRoute(RoutePath.main, loggedIn, loggingIn)).toBeUndefined();
    expect(getNextAccountRoute(RoutePath.settings, newAccount, creating)).toBeUndefined();
  });

  it('should not show screens from before when going back to them', () => {
    expect(getRedirect(RoutePath.account, revoked)).toBe(RoutePath.main);
    expect(getRedirect(RoutePath.login, tooManyDevices)).toBe(RoutePath.tooManyDevices);
    expect(getRedirect(RoutePath.login, loggedOut)).toBeUndefined();
    expect(getRedirect(RoutePath.settings, revoked)).toBeUndefined();
    // The login may have succeeded while something else was open.
    expect(getRedirect(RoutePath.login, loggedIn)).toBe(RoutePath.main);
    expect(getRedirect(RoutePath.login, newAccount)).toBe(RoutePath.expired);
    for (const loginState of [loggedIn, expired, timeAdded, newAccount]) {
      expect(getRedirect(RoutePath.expired, loginState)).toBeUndefined();
      expect(getRedirect(RoutePath.account, loginState)).toBeUndefined();
    }
  });

  it('should move between login and too many devices', () => {
    expect(getNextAccountRoute(RoutePath.login, tooManyDevices)).toBe(RoutePath.tooManyDevices);
    expect(getNextAccountRoute(RoutePath.login, failedTooManyDevices)).toBe(
      RoutePath.tooManyDevices,
    );
    expect(getNextAccountRoute(RoutePath.tooManyDevices, tooManyDevices)).toBeUndefined();
    expect(getNextAccountRoute(RoutePath.tooManyDevices, loggedOut)).toBe(RoutePath.login);
  });

  it('should stay on login while logging in or after a failure', () => {
    expect(getNextAccountRoute(RoutePath.login, loggedOut)).toBeUndefined();
    expect(getNextAccountRoute(RoutePath.login, loggingIn)).toBeUndefined();
    expect(getNextAccountRoute(RoutePath.login, failed)).toBeUndefined();
  });

  it('should confirm added time only where the user is adding it', () => {
    for (const route of [RoutePath.expired, RoutePath.redeemVoucher]) {
      expect(getNextAccountRoute(route, timeAdded)).toBe(RoutePath.timeAdded);
      expect(getNextAccountRoute(route, loggedIn)).toBeUndefined();
      expect(getNextAccountRoute(route, expired)).toBeUndefined();
    }
    expect(getNextAccountRoute(RoutePath.account, timeAdded)).toBeUndefined();
  });

  it('should close the account screens when the account is gone', () => {
    for (const route of [
      RoutePath.account,
      RoutePath.deleteAccount,
      RoutePath.manageDevices,
      RoutePath.expired,
      RoutePath.redeemVoucher,
      '/main/voucher/success/2027-01-01T00:00:00.000Z/2592000',
      RoutePath.timeAdded,
      RoutePath.setupFinished,
    ]) {
      expect(getNextAccountRoute(route, loggedOut), route).toBe(RoutePath.main);
      expect(getNextAccountRoute(route, revoked), route).toBe(RoutePath.main);
    }
  });
});
