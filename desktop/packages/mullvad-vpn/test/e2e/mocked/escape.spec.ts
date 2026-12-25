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
    await dropdown.click();
    await expect(option).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(option).not.toBeVisible();
    await util.expectRoute(RoutePath.editApiAccessMethods);

    await page.keyboard.press('Escape');
    await util.expectRoute(RoutePath.apiAccessMethods);
  });
});
