import { expect, test } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import { RoutePath } from '../../../../src/shared/routes';
import { minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { createHelpers, MainLayoutHelpers } from '../main-layout/helpers';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';

const ACCOUNT_NUMBER = '1234123412341234';

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;

test.describe('Account', () => {
  test.beforeEach(async () => {
    ({ app, page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    helpers = createHelpers(app, page, util);
    await routes.main.waitForRoute();
    await helpers.setAccount('logged-in');
    await routes.main.gotoAccount();
  });

  test.afterEach(async () => {
    await util?.closePage();
  });

  const number = () => page.getByTestId('account-number');
  // The notice next to the page can have the same buttons. The menu is on top of the page.
  const button = (name: string) =>
    page.getByTestId('page-column').getByRole('button', { name, exact: true });

  test('Should show and hide the account number without moving anything', async () => {
    await expect(page.getByTestId('device-name')).toHaveText('Ideal Bongo');
    await expect(number()).not.toContainText('1234');
    const before = await button('Show account number').boundingBox();

    await button('Show account number').click();
    await expect(number()).toHaveText('1234 1234 1234 1234');
    expect(await button('Hide account number').boundingBox()).toEqual(before);

    await button('Hide account number').click();
    await expect(number()).not.toContainText('1234');
  });

  test('Should copy the account number', async () => {
    await page.evaluate(() => {
      Object.defineProperty(navigator, 'clipboard', {
        value: { writeText: (text: string) => Object.assign(window, { copied: text }) },
      });
    });
    await button('Copy account number').click();
    await expect(page.getByText('Copied Mullvad account number to clipboard')).toBeAttached();
    expect(await page.evaluate('window.copied')).toBe(ACCOUNT_NUMBER);
  });

  test('Should say when there is no time left', async () => {
    const before = await button('Add time').boundingBox();
    await helpers.setAccount('out-of-time');
    await expect(page.getByTestId('paid-until')).toHaveText('Out of time');
    expect(await button('Add time').boundingBox()).toEqual(before);

    await button('Add time').click();
    await util.expectRoute(RoutePath.expired);
  });

  test('Should add time before it runs out', async () => {
    const day = 24 * 60 * 60 * 1000;
    const refresh = (days: number) =>
      util.ipc.account[''].notify({ expiry: new Date(Date.now() + days * day).toISOString() });
    const title = (text: string) =>
      page.getByTestId('page-column').getByText(text, { exact: true });

    await button('Add time').click();
    await util.expectRoute(RoutePath.expired);
    await expect(title('Add time')).toBeVisible();
    // The account is read again in the background, which leaves the page open.
    await refresh(200);
    await expect(page.getByTestId('time-left')).toHaveText('199 days left');
    await util.expectRoute(RoutePath.expired);

    await routes.expired.gotoRedeemVoucher();
    await refresh(100);
    await expect(page.getByTestId('time-left')).toHaveText('99 days left');
    await util.expectRoute(RoutePath.redeemVoucher);

    await page.keyboard.press('Escape');
    await util.expectRoute(RoutePath.expired);
    await refresh(-1);
    await expect(title('Out of time')).toBeVisible();
    // The notice leads to the page that is already open, which must not open it again.
    await page.getByTestId('notice-slot').getByRole('button', { name: 'Add time' }).click();
    await page.keyboard.press('Escape');
    await util.expectRoute(RoutePath.account);
  });

  test('Should log out and go back to the main screen', async () => {
    const [source] = await Promise.all([
      util.ipc.account.logout.expect(),
      button('Log out').click(),
    ]);
    expect(source).toBe('gui-logout-button');
    await helpers.setAccount('logged-out');
    await routes.main.waitForRoute();
  });

  test.describe('Delete account', () => {
    const openConfirmation = async () => {
      await button('More actions').click();
      await button('Delete account').click();
      await util.expectRoute(RoutePath.deleteAccount);
      await expect(button('Continue')).toBeDisabled();
      await page.getByRole('checkbox').check();
      await button('Continue').click();
      await util.expectRoute(RoutePath.deleteAccountConfirmation);
    };
    const input = () => page.getByTestId('account-number-input');

    test('Should delete the account after its number was entered', async () => {
      await openConfirmation();
      await expect(page.getByText('You will lose your remaining 289 days.')).toBeVisible();
      await input().fill('1234');
      await button('Delete').click();
      await expect(page.getByText('Account number must match')).toBeVisible();
      await expect(input()).toHaveAttribute('aria-invalid', 'true');
      await util.expectRoute(RoutePath.deleteAccountConfirmation);

      await input().fill('1234 1234 1234 1234');
      await expect(page.getByText('Account number must match')).toHaveCount(0);
      // The daemon logs out as part of it.
      const [deletedNumber] = await Promise.all([
        util.ipc.account.delete.expect({ type: 'success' }),
        button('Delete').click(),
      ]);
      expect(deletedNumber).toBe(ACCOUNT_NUMBER);
      await util.expectRoute(RoutePath.accountDeleted);
      await helpers.setAccount('logged-out');

      await button('Go to login').click();
      await routes.login.waitForRoute();
      await page.keyboard.press('Escape');
      await routes.main.waitForRoute();
    });

    test('Should stay when the account could not be deleted', async () => {
      await openConfirmation();
      await util.ipc.account.delete.handle({ type: 'error', error: 'unreachable' });
      const before = await button('Delete').boundingBox();
      await input().fill(ACCOUNT_NUMBER);
      await button('Delete').click();
      await expect(page.getByText('Unable to reach API')).toBeVisible();
      await expect(button('Delete')).toBeEnabled();
      expect(await button('Delete').boundingBox()).toEqual(before);
      await util.expectRoute(RoutePath.deleteAccountConfirmation);
    });

    test('Should say when the account may be deleted', async () => {
      await helpers.setWindowSize(minWindowSize);
      await openConfirmation();
      await util.ipc.account.delete.handle({ type: 'error', error: 'unknown' });
      const before = await button('Delete').boundingBox();
      await input().fill(ACCOUNT_NUMBER);
      await button('Delete').click();
      const problem = page.getByText(
        'The API did not answer, so the account may already be deleted',
      );
      await expect(problem).toBeVisible();
      // All of it can be read, also in the smallest window.
      expect(
        await problem.evaluate((element) => element.scrollWidth - element.clientWidth),
      ).toBeLessThanOrEqual(0);
      await expect(button('Delete')).toBeEnabled();
      expect(await button('Delete').boundingBox()).toEqual(before);

      // The daemon finds out later that the account is gone.
      await helpers.setAccount('removed');
      await helpers.waitForTransitions();
      await expect(problem).toBeVisible();
      await util.expectRoute(RoutePath.deleteAccountConfirmation);
    });

    test('Should ask again after going back', async () => {
      await openConfirmation();
      await page.keyboard.press('Escape');
      await util.expectRoute(RoutePath.deleteAccount);
      await expect(page.getByRole('checkbox')).not.toBeChecked();
    });

    test('Should have nothing to delete once logged out', async () => {
      await openConfirmation();
      await helpers.setAccount('logged-out');
      await routes.main.waitForRoute();
    });
  });
});
