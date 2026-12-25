import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { urls } from '../../../src/shared/constants';
import { RoutePath } from '../../../src/shared/routes';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

const MESSAGE = 'The mole is stuck & needs help';

let page: Page;
let util: MockedTestUtils;

test.describe('Problem report', () => {
  test.beforeAll(async () => {
    ({ page, util } = await startMockedApp());
    await util.expectRoute(RoutePath.main);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Support' }).click();
    await page.getByRole('button', { name: 'Report a problem' }).click();
    await util.expectRoute(RoutePath.problemReport);
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  test('Should only be possible to review a message which is not empty', async () => {
    const reviewButton = page.getByRole('button', { name: 'Review issue' });
    await expect(reviewButton).toBeDisabled();

    await page.getByRole('textbox', { name: 'What happened?' }).fill(MESSAGE);
    await expect(reviewButton).toBeEnabled();
  });

  test('Should open exactly the reviewed text as a Krtek issue', async () => {
    await page.getByRole('button', { name: 'Review issue' }).click();
    const reviewedText = await page.getByRole('textbox', { name: 'Report a problem' }).inputValue();
    expect(reviewedText).toContain(MESSAGE);
    expect(reviewedText).toContain('App version: ');

    const [url] = await Promise.all([
      util.ipc.app.openUrl.expect(),
      page.getByRole('button', { name: 'Open GitHub issue' }).click(),
    ]);
    const openedUrl = new URL(String(url));
    expect(openedUrl.origin + openedUrl.pathname).toBe(urls.newIssue);
    expect(openedUrl.searchParams.get('body')).toBe(reviewedText);
  });

  test('Should keep the message when going back to edit it', async () => {
    await page.getByRole('button', { name: 'Edit message' }).click();
    await expect(page.getByRole('textbox', { name: 'What happened?' })).toHaveValue(MESSAGE);
  });
});
