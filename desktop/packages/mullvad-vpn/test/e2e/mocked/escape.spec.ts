import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { RoutePath } from '../../../src/shared/routes';
import { RoutesObjectModel } from '../route-object-models';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;

test.describe('Escape', () => {
  test.beforeAll(async () => {
    ({ page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    await routes.main.waitForRoute();
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  test('Should close an open dropdown before leaving the page', async () => {
    await routes.main.gotoSettings();
    await page.getByRole('button', { name: 'API access' }).click();
    await util.expectRoute(RoutePath.apiAccessMethods);
    await page.getByRole('button', { name: 'Add', exact: true }).click();
    await util.expectRoute(RoutePath.editApiAccessMethods);

    const dropdown = page.getByRole('listbox').first();
    const option = dropdown.getByRole('option', { name: 'SOCKS5 remote' });
    const heading = page.getByRole('heading', { level: 1 });
    const editHeading = await heading.textContent();
    await dropdown.click();
    await expect(option).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(option).not.toBeVisible();
    await expect(heading).toHaveText(editHeading!);

    // Also when Escape follows as fast as it can.
    await dropdown.evaluate(async (element) => {
      element.firstElementChild!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      await Promise.resolve();
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    });
    await expect(option).not.toBeVisible();
    await expect(heading).toHaveText(editHeading!);

    await page.keyboard.press('Escape');
    await util.expectRoute(RoutePath.apiAccessMethods);

    // Going back uses the key up, so that it can't also close a dialog that asks about leaving.
    const isUsedUp = page.evaluate(
      () =>
        new Promise((resolve) =>
          window.addEventListener('keydown', (event) => resolve(event.defaultPrevented), {
            once: true,
          }),
        ),
    );
    await page.keyboard.press('Escape');
    expect(await isUsedUp).toBe(true);
    await util.expectRoute(RoutePath.settings);
    await page.keyboard.press('Escape');
    await routes.main.waitForRoute();
  });

  test('Should open a dialog again right after Escape closed it', async () => {
    await routes.main.gotoSettings();
    await routes.settings.gotoVpnSettings();
    const dialog = page.locator('dialog[open]');
    const lockdownMode = page.getByRole('switch', { name: 'Lockdown mode' });
    await lockdownMode.click();
    await expect(dialog).toBeVisible();

    // Before the next frame is drawn, which can take a while on a slow system.
    await lockdownMode.evaluate(async (element: HTMLElement) => {
      document.querySelector<HTMLDialogElement>('dialog[open]')!.requestClose();
      await Promise.resolve();
      element.click();
      await new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve, 100)));
    });
    await expect(dialog).toContainText('Enable anyway');

    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await util.expectRoute(RoutePath.vpnSettings);
  });
});
