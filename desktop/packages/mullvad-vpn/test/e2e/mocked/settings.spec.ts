import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { RoutePath } from '../../../src/shared/routes';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

let page: Page;
let util: MockedTestUtils;

test.beforeAll(async () => {
  ({ page, util } = await startMockedApp());
  await util.expectRoute(RoutePath.main);
});

test.afterAll(async () => {
  await util?.closePage();
});

test('Account button should be displayed correctly', async () => {
  const accountButton = page.getByLabel('Account settings');
  await expect(accountButton).toBeVisible();
});

test('Account info should be displayed correctly', async () => {
  const expiryText = page.getByTestId('time-left');
  await expect(expiryText).toHaveText('29 days left');

  /**
   * 729 days left
   * Add a one-second margin to the test, since it randomly fails in Github Actions otherwise
   */
  await util.ipc.account[''].notify({
    expiry: new Date(Date.now() + 730 * 24 * 60 * 60 * 1000 - 1000).toISOString(),
  });
  await expect(expiryText).toHaveText('729 days left');

  /**
   * 2 years left
   */
  await util.ipc.account[''].notify({
    expiry: new Date(Date.now() + 731 * 24 * 60 * 60 * 1000).toISOString(),
  });
  await expect(expiryText).toHaveText('2 years left');

  /**
   * Expiry 1 day ago should show 'out of time'
   */
  await util.ipc.account[''].notify({
    expiry: new Date(Date.now() - 1 * 24 * 60 * 60 * 1000).toISOString(),
  });
  await expect(expiryText).not.toBeVisible();
  await expect(page.getByLabel('Account settings')).toContainText('Out of time');
});

test('Settings Page', async () => {
  await page.click('button[aria-label="Settings"]');
  await util.expectRoute(RoutePath.settings);

  const title = page.locator('h1');
  await expect(title).toContainText('Settings');

  const backButton = page.locator('button[aria-label="Back"]');
  await expect(backButton).toBeVisible();
});
