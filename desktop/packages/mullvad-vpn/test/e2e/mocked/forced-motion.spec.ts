import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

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

    // Every frame until the page has settled.
    const positions = await page.evaluate(async () => {
      const gear = document.querySelector('[data-testid="settings-button"]')!;
      const seen = new Set<string>();
      const isMoving = () =>
        document
          .getAnimations()
          .some(({ effect }) =>
            (effect as KeyframeEffect | null)?.pseudoElement?.startsWith('::view-transition'),
          );

      do {
        await new Promise((resolve) => requestAnimationFrame(resolve));
        const { x, y } = gear.getBoundingClientRect();
        seen.add(`${x},${y}`);
      } while (isMoving());

      return [...seen];
    });

    expect(positions).toHaveLength(1);
  });
});

async function expectToTakeTime(action: () => Promise<void> | void, minimumDuration: number) {
  const startTime = Date.now();
  await action();
  const duration = Date.now() - startTime;
  expect(duration).toBeGreaterThan(minimumDuration);
}
