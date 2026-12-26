import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import { RoutePath } from '../../../src/shared/routes';
import { RoutesObjectModel } from '../route-object-models';
import { MockedTestUtils, startMockedApp } from './mocked-utils';

let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;

test.describe('Transitions and animations', () => {
  test.skip(process.platform !== 'linux');

  test.beforeAll(async () => {
    ({ page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    await util.setReducedMotion('no-preference');

    await routes.main.waitForRoute();
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  test('Should navigate with transitions', async () => {
    await expectToTakeTime(() => routes.main.gotoSettings(), 450);
    await expectToTakeTime(() => routes.vpnSettings.goBack(), 450);

    await util.ipc.account.device.notify({
      type: 'logged out',
      deviceState: { type: 'logged out' },
    });
    await expectToTakeTime(() => routes.main.gotoLogin(), 450);
  });

  test('Should keep the left column in place while a page slides in', async () => {
    await routes.main.selectors.settingsButton().click();

    // What slides are pictures of the parts that have a name, and only the page has one.
    const { positions, sliding } = await page.evaluate(async () => {
      const gear = document.querySelector('[data-testid="settings-button"]')!;
      const positions = new Set<string>();
      const sliding = new Set<string>();
      const getSliding = () =>
        document
          .getAnimations()
          .map(({ effect }) => (effect as KeyframeEffect | null)?.pseudoElement ?? '')
          .filter((pseudoElement) => pseudoElement.startsWith('::view-transition'));

      const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

      while (getSliding().length === 0) {
        await nextFrame();
      }
      while (getSliding().length > 0) {
        const { x, y } = gear.getBoundingClientRect();
        positions.add(`${x},${y}`);
        getSliding().forEach((pseudoElement) => sliding.add(pseudoElement));
        await nextFrame();
      }

      return { positions: [...positions], sliding: [...sliding].sort() };
    });

    expect(positions).toHaveLength(1);
    expect(sliding).toEqual(['::view-transition-new(page)', '::view-transition-old(page)']);
  });

  test('Should open what was clicked in the left column while a page slides in', async () => {
    await routes.vpnSettings.goBackToRoute(RoutePath.main);
    await routes.main.selectors.settingsButton().click();
    await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(resolve)));

    // The real position, because a picture of the column would not take the click.
    const { x, y, width, height } = (await routes.main.selectors.accountPill().boundingBox())!;
    await page.mouse.click(x + width / 2, y + height / 2);

    await routes.login.waitForRoute();
    await expect(page.getByRole('heading', { level: 1, name: 'Log in' })).toBeVisible();
  });
});

async function expectToTakeTime(action: () => Promise<void> | void, minimumDuration: number) {
  const startTime = Date.now();
  await action();
  const duration = Date.now() - startTime;
  expect(duration).toBeGreaterThan(minimumDuration);
}
