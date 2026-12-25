import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { RoutesObjectModel } from '../route-object-models';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;

test.describe('Device revoked', () => {
  test.beforeAll(async () => {
    ({ page, util } = await startMockedApp());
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
  });
});
