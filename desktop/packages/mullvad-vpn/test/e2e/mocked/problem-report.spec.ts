import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { urls } from '../../../src/shared/constants';
import { ErrorStateCause } from '../../../src/shared/daemon-rpc-types';
import { RoutePath } from '../../../src/shared/routes';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

const MESSAGE = 'The mole is stuck & needs help';

let page: Page;
let util: MockedTestUtils;

test.describe('Problem report', () => {
  test.beforeEach(async () => {
    ({ page, util } = await startMockedApp());
    await util.expectRoute(RoutePath.main);
    await util.ipc.tunnel[''].notify({
      state: 'error',
      details: { cause: ErrorStateCause.setDnsError },
    });
    await page.getByRole('button', { name: 'Troubleshoot' }).click();
    await page.getByRole('button', { name: 'Send problem report' }).click();
    await util.expectRoute(RoutePath.problemReport);
  });

  test.afterEach(async () => {
    await util?.closePage();
  });

  const messageInput = () => page.getByRole('textbox', { name: 'What happened?' });
  const reviewButton = () => page.getByRole('button', { name: 'Review issue' });

  test('Should only be possible to review a message which is not empty', async () => {
    await expect(reviewButton()).toBeDisabled();
    await messageInput().fill(MESSAGE);
    await expect(reviewButton()).toBeEnabled();
  });

  test('Should open exactly the reviewed text as a Krtek issue', async () => {
    await messageInput().fill(MESSAGE);
    await reviewButton().click();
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
    await messageInput().fill(MESSAGE);
    await reviewButton().click();
    await page.getByRole('button', { name: 'Edit message' }).click();
    await expect(messageInput()).toHaveValue(MESSAGE);
  });
});
