import { expect, test } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import { RoutePath } from '../../../src/shared/routes';
import { RoutesObjectModel } from '../route-object-models';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

interface Leaving {
  calls: { logout: number; disconnect: number };
  finishDisconnect: () => void;
}

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;

test.describe('Device revoked', () => {
  test.beforeAll(async () => {
    ({ app, page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    await routes.main.waitForRoute();
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  // The main screen stays, because WireGuard still works.
  async function revokeDevice() {
    await util.ipc.account.device.notify({ type: 'revoked', deviceState: { type: 'revoked' } });
    await expect(routes.main.getAccountNoticeTitle()).toHaveText('Device is inactive');
    await routes.main.waitForRoute();
  }

  async function login() {
    await util.ipc.account.device.notify({
      type: 'logged in',
      deviceState: {
        type: 'logged in',
        accountAndDevice: {
          accountNumber: '1234123412341234',
          device: {
            id: '1',
            name: 'Test',
            created: new Date(),
          },
        },
      },
    });
  }

  // Counts the calls that end the old session. The disconnect call waits for finishDisconnect().
  async function handleLeaving({ failLogout }: { failLogout: boolean }) {
    const events = {
      logout: util.ipc.account.logout.eventKey,
      disconnect: util.ipc.tunnel.disconnect.eventKey,
    };
    await app.evaluate(
      ({ ipcMain }, { events, failLogout }) => {
        const leaving: Leaving = {
          calls: { logout: 0, disconnect: 0 },
          finishDisconnect: () => {},
        };
        (globalThis as unknown as { leaving: Leaving }).leaving = leaving;

        ipcMain.removeHandler(events.logout);
        ipcMain.handle(events.logout, () => {
          leaving.calls.logout++;
          return failLogout
            ? { type: 'error', message: 'Logout failed' }
            : { type: 'success', value: undefined };
        });
        ipcMain.removeHandler(events.disconnect);
        ipcMain.handle(events.disconnect, () => {
          leaving.calls.disconnect++;
          return new Promise((resolve) => {
            leaving.finishDisconnect = () => resolve({ type: 'success', value: undefined });
          });
        });
      },
      { events, failLogout },
    );
  }

  function getLeavingCalls() {
    return app.evaluate(() => (globalThis as unknown as { leaving: Leaving }).leaving.calls);
  }

  function finishDisconnect() {
    return app.evaluate(() =>
      (globalThis as unknown as { leaving: Leaving }).leaving.finishDisconnect(),
    );
  }

  test('Should show a notice on the main view', async () => {
    await revokeDevice();

    await expect(routes.main.selectors.mullvadSwitch()).toBeDisabled();
    await expect(routes.main.selectors.selectLocationButton()).toBeDisabled();
    await expect(routes.main.selectors.accountPill()).toHaveText('Log in');
  });

  test('Should warn that going to login unblocks the internet', async () => {
    const warning = page.getByText('Going to login will unblock the Internet on this device.');

    await revokeDevice();
    await expect(warning).not.toBeVisible();

    await util.ipc.tunnel[''].notify({ state: 'disconnecting', details: 'block' });
    await expect(warning).toBeVisible();

    await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: false });
    await expect(warning).not.toBeVisible();
  });

  test('Should not go back to a screen of the account that is gone', async () => {
    await login();
    await routes.main.gotoAccount();
    await routes.main.selectors.settingsButton().click();
    await util.expectRoute(RoutePath.settings);
    await util.ipc.account.device.notify({ type: 'revoked', deviceState: { type: 'revoked' } });
    await expect(routes.main.getAccountNoticeTitle()).toHaveText('Device is inactive');

    // Also not when there is another account by then.
    await login();
    await expect(routes.main.getAccountNoticeTitle()).not.toBeVisible();
    await util.expectRoute(RoutePath.settings);
    await routes.main.selectors.backButton().click();
    await routes.main.waitForRoute();
  });

  test.describe('Leaving device revoked', () => {
    test.beforeEach(async () => {
      await revokeDevice();
    });

    test('Should offer to log in after being logged out', async () => {
      await util.ipc.account.device.notify({
        type: 'logged out',
        deviceState: { type: 'logged out' },
      });
      await expect(routes.main.getAccountNoticeTitle()).not.toBeVisible();
      await expect(routes.main.selectors.loginRow()).toBeEnabled();
      await routes.main.waitForRoute();
    });

    test('Should be usable again after being logged in', async () => {
      await login();
      await expect(routes.main.getAccountNoticeTitle()).not.toBeVisible();
      await expect(routes.main.selectors.mullvadSwitch()).toBeEnabled();
      await routes.main.waitForRoute();
    });

    // Both ways to login end the old session first.
    for (const name of ['Go to login', 'Log in']) {
      test(`Should end the session and open login with "${name}"`, async () => {
        await util.ipc.account.logout.handle();
        await Promise.all([
          util.ipc.tunnel.disconnect.expect(),
          page.getByTestId('status-column').getByRole('button', { name, exact: true }).click(),
        ]);
        await routes.login.waitForRoute();

        await routes.main.selectors.backButton().click();
        await routes.main.waitForRoute();
      });
    }

    test('Should ask before "Log in" unblocks the internet', async () => {
      await util.ipc.account.logout.handle();
      await util.ipc.tunnel[''].notify({ state: 'disconnecting', details: 'block' });

      await routes.main.selectors.accountPill().click();
      const dialog = page.getByRole('dialog');
      await expect(dialog).toContainText('unblock the Internet');
      await dialog.getByRole('button', { name: 'Back' }).click();
      await expect(dialog).not.toBeVisible();
      await routes.main.waitForRoute();

      await routes.main.selectors.accountPill().click();
      await Promise.all([
        util.ipc.tunnel.disconnect.expect(),
        dialog.getByRole('button', { name: 'Go to login' }).click(),
      ]);
      await routes.login.waitForRoute();

      await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: false });
      await routes.main.selectors.backButton().click();
      await routes.main.waitForRoute();
    });

    test('Should not leave a page that was opened while the session ended', async () => {
      await handleLeaving({ failLogout: false });

      await page.getByRole('button', { name: 'Go to login' }).click();
      await expect.poll(getLeavingCalls).toEqual({ logout: 1, disconnect: 1 });
      await routes.main.gotoSettings();
      await finishDisconnect();

      // The notice can be used again once everything is done.
      await expect(page.getByRole('button', { name: 'Go to login' })).toBeEnabled();
      await util.expectRoute(RoutePath.settings);
      await routes.main.selectors.backButton().click();
      await routes.main.waitForRoute();
    });

    test('Should keep blocking and stay when the session could not be ended', async () => {
      await handleLeaving({ failLogout: true });

      const goToLogin = page.getByRole('button', { name: 'Go to login' });
      await goToLogin.click();
      await expect.poll(getLeavingCalls).toEqual({ logout: 1, disconnect: 0 });
      await expect(goToLogin).toBeEnabled();
      await routes.main.waitForRoute();
    });
  });
});
