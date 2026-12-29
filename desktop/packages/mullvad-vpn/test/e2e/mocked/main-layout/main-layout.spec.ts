import { expect, Locator, test } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';
import {
  createHelpers,
  Layout,
  longNames,
  MainLayoutHelpers,
  MainState,
  otherStates,
  stripStates,
} from './helpers';

// Nothing may move under the mouse when the state of a connection changes.

const TOLERANCE = 0.5;

const windowSizes = [
  { name: 'default', size: defaultWindowSize },
  { name: 'smallest', size: minWindowSize },
  { name: 'large', size: { width: 1200, height: 900 } },
];

const allStates = [...stripStates, ...otherStates];

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;

test.describe('Main layout', () => {
  test.beforeAll(async () => {
    ({ app, page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    helpers = createHelpers(app, page, util);
    await routes.main.waitForRoute();
    await page.evaluate(() => document.fonts.ready);
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  const showState = async (state: MainState, deviceName?: string) => {
    await helpers.setState(state, deviceName);
    await expect(page.getByTestId('headline')).toHaveText(state.headline);
    await expect(page.getByTestId('headline-subtitle')).toHaveText(state.subtitle);
    await expect(page.getByTestId('mascot')).toHaveAttribute('data-mascot', state.mascot);
    await helpers.waitForTransitions();
  };

  const expectSameLayout = (actual: Layout, expected: Layout, message: string) => {
    expect(Object.keys(actual).sort(), message).toEqual(Object.keys(expected).sort());
    for (const [name, position] of Object.entries(expected)) {
      for (const [side, value] of Object.entries(position)) {
        const actualValue = actual[name][side as keyof typeof position]!;
        const difference = Math.abs(actualValue - value);
        expect(difference, `${message}: ${name} ${side}`).toBeLessThanOrEqual(TOLERANCE);
      }
    }
  };

  const expectInside = async (inner: Locator, outer: Locator, message: string) => {
    const innerBox = (await inner.boundingBox())!;
    const outerBox = (await outer.boundingBox())!;
    expect(innerBox.x, message).toBeGreaterThanOrEqual(outerBox.x - TOLERANCE);
    expect(innerBox.y, message).toBeGreaterThanOrEqual(outerBox.y - TOLERANCE);
    expect(innerBox.x + innerBox.width, message).toBeLessThanOrEqual(
      outerBox.x + outerBox.width + TOLERANCE,
    );
    expect(innerBox.y + innerBox.height, message).toBeLessThanOrEqual(
      outerBox.y + outerBox.height + TOLERANCE,
    );
  };

  const expectNothingCutOff = async (message: string) => {
    const problems = await page.evaluate(() => {
      const problems: string[] = [];
      const pageColumn = document.querySelector('[data-testid="page-column"] main')!;
      if (pageColumn.scrollHeight > pageColumn.clientHeight) {
        problems.push('the main screen scrolls');
      }

      // The width of the text itself, which an ellipsis doesn't change.
      const headline = document.querySelector('[data-testid="headline"]')!;
      const headlineText = document.createRange();
      headlineText.selectNodeContents(headline);
      const textWidth = headlineText.getBoundingClientRect().width;
      const availableWidth = headline.parentElement!.clientWidth;
      if (textWidth > availableWidth) {
        problems.push(`the headline is ${textWidth} wide and has ${availableWidth}`);
      }

      // A notice with a button shows all of it, and other notices end with an ellipsis.
      const slot = document.querySelector('[data-testid="notice-slot"]')!;
      if (slot.scrollHeight > slot.clientHeight) {
        problems.push('the notice is higher than its place');
      }

      const column = document.querySelector('[data-testid="status-column"]')!;
      const columnRight = column.getBoundingClientRect().right;
      column.querySelectorAll('*').forEach((element) => {
        if (element.getBoundingClientRect().right > columnRight) {
          problems.push(`${element.getAttribute('data-testid') ?? element.tagName} is too wide`);
        }
      });

      const parts = ['mascot', 'headline', 'headline-subtitle', 'notice-slot', 'settings-button'];
      const boxes = parts.map((testId) =>
        document.querySelector(`[data-testid="${testId}"]`)!.getBoundingClientRect(),
      );
      for (let i = 1; i < boxes.length; i++) {
        if (boxes[i].top < boxes[i - 1].bottom - 0.5) {
          problems.push(`${parts[i]} overlaps ${parts[i - 1]}`);
        }
      }
      return problems;
    });

    expect(problems, message).toEqual([]);
  };

  for (const { name: sizeName, size } of windowSizes) {
    test.describe(`${sizeName} window`, () => {
      test.beforeAll(async () => {
        await helpers.setWindowSize(size);
      });

      test('Should keep every control in place in every state', async () => {
        const measured: Record<string, Layout> = {};
        for (const state of allStates) {
          await showState(state);
          measured[state.name] = await helpers.measure();
        }

        await test.info().attach(`positions-${sizeName}.json`, {
          body: JSON.stringify(measured, undefined, 2),
          contentType: 'application/json',
        });

        const expected = measured[stripStates[0].name];
        // Guards against comparing nothing.
        expect(Object.keys(expected)).toHaveLength(16);
        for (const state of allStates) {
          expectSameLayout(measured[state.name], expected, state.name);
        }
      });

      test('Should not cut off or overlap anything', async () => {
        for (const state of allStates) {
          await showState(state);
          await expectNothingCutOff(state.name);
        }
      });

      test('Should show all of the notices that have a button', async () => {
        const slot = page.getByTestId('notice-slot');
        const withButton = allStates.filter(
          ({ account, unblocks }) => unblocks || ['out-of-time', 'removed'].includes(account),
        );
        for (const state of withButton) {
          await showState(state);
          // Not every notice is in a box.
          const text = slot
            .getByTestId(/^(notice-text|notificationSubTitle|traffic-note)$/)
            .first();
          const [scrollHeight, clientHeight] = await text.evaluate((element) => [
            element.scrollHeight,
            element.clientHeight,
          ]);
          expect(scrollHeight, state.name).toBeLessThanOrEqual(clientHeight);
          const button = state.unblocks
            ? slot.getByRole('button', { name: 'Unblock' })
            : slot.getByRole('button');
          await expectInside(button, slot, state.name);
        }
      });

      test('Should show all of the notice about Lockdown mode', async () => {
        const settings = await page.evaluate(() => window.ipc.state.get().settings);
        const app = { absolutepath: '/opt/app', name: 'App', deletable: true };
        for (const withExcludedApps of [false, true]) {
          for (const [account, text] of [
            ['logged-in', 'Turn on Mullvad, or turn off Lockdown mode, to unblock the internet.'],
            [
              'logged-out',
              'Turn off Lockdown mode, or log in and turn on Mullvad, to unblock the internet.',
            ],
          ] as const) {
            await helpers.setState({ ...stripStates[0], account });
            await util.ipc.settings[''].notify({
              ...settings,
              splitTunnel: { enableExclusions: withExcludedApps, appsList: [] },
            });
            await util.ipc.splitTunneling[''].notify([app]);
            await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: true });

            const notice = page.getByTestId('notice-slot').getByTestId('notice-text');
            await expect(notice).toContainText(text);
            const [scrollHeight, clientHeight] = await notice.evaluate((element) => [
              element.scrollHeight,
              element.clientHeight,
            ]);
            const name = `${account}, excluded apps ${withExcludedApps}`;
            expect(scrollHeight, name).toBeLessThanOrEqual(clientHeight);
            await expectInside(notice, page.getByTestId('notice-slot'), name);
          }
        }
        await util.ipc.settings[''].notify(settings);
        await util.ipc.splitTunneling[''].notify([]);
      });

      test('Should keep every control in place with long names', async () => {
        await showState(stripStates[4]);
        const expected = await helpers.measure();

        await showState(longNames.state, longNames.deviceName);
        expectSameLayout(await helpers.measure(), expected, 'long names');
        await expectNothingCutOff('long names');
        await expect(page.getByTestId('time-left')).toHaveText('289 days left');

        // A long value gives way to the title of its row.
        for (const testId of ['active-features-row', 'wireguard-row']) {
          const [scrollWidth, clientWidth] = await page
            .getByTestId(testId)
            .getByTestId('row-title')
            .evaluate((element) => [element.scrollWidth, element.clientWidth]);
          expect(scrollWidth, testId).toBeLessThanOrEqual(clientWidth);
        }
      });

      test('Should keep the left column in place on every page', async () => {
        await showState(stripStates[4]);
        const main = await helpers.measure();
        const leftColumn = ['gear', 'account', 'mascot', 'headline', 'noticeSlot'];
        const pick = (layout: Layout, names: string[]) =>
          Object.fromEntries(names.map((name) => [name, layout[name]]));

        const pages = [
          { open: () => routes.main.gotoSettings(), route: RoutePath.settings },
          { open: () => routes.main.gotoSelectLocation(), route: RoutePath.selectLocation },
          { open: () => routes.main.gotoAccount(), route: RoutePath.account },
          { open: () => routes.main.gotoActiveFeatures(), route: RoutePath.activeFeatures },
          { open: () => routes.main.gotoConnectionDetails(), route: RoutePath.connectionDetails },
        ];
        let back: Layout | undefined;
        for (const { open, route } of pages) {
          await open();
          const layout = await helpers.measure();
          expectSameLayout(pick(layout, leftColumn), pick(main, leftColumn), route);

          back ??= pick(layout, ['back']);
          expectSameLayout(pick(layout, ['back']), back, route);

          await page.getByTestId('back-button').click();
          await routes.main.waitForRoute();
        }
      });
    });
  }

  test('Should have the sizes of the design', async () => {
    await helpers.setWindowSize(defaultWindowSize);
    await showState(stripStates[4]);
    const layout = await helpers.measure();

    // From spec.md, sections 3 and 5.
    expectSameLayout(
      Object.fromEntries(
        Object.entries(layout).filter(([name]) =>
          ['mullvadRow', 'mullvadSwitch', 'wireGuardSwitch', 'gear', 'account', 'mascot'].includes(
            name,
          ),
        ),
      ),
      {
        mullvadRow: { x: 353, y: 115, width: 422, height: 56 },
        mullvadSwitch: { x: 715, y: 127, width: 52, height: 32 },
        wireGuardSwitch: { x: 715, y: 425, width: 52, height: 32 },
        gear: { x: 22, y: 592, width: 28, height: 28 },
        account: { x: 64, y: 588, height: 36 },
        mascot: { x: 24, y: 89, width: 296, height: 216 },
      },
      'design',
    );
  });

  test('Should center dialogs on the window', async () => {
    for (const { size } of windowSizes) {
      await helpers.setWindowSize(size);
      await showState(stripStates[0]);
      await util.ipc.accountHistory[''].notify('1234123412341234');
      await routes.main.gotoLogin();
      await routes.login.clearAccountHistory();

      const dialog = page.locator('dialog[open]');
      await expect(dialog).toHaveCSS('scale', '1');
      const { x, y, width, height } = (await dialog.boundingBox())!;
      expect(width).toBeLessThanOrEqual(400);
      expect(Math.abs(x + width / 2 - size.width / 2)).toBeLessThanOrEqual(1);
      expect(Math.abs(y + height / 2 - size.height / 2)).toBeLessThanOrEqual(1);

      // Escape closes only the dialog.
      await page.keyboard.press('Escape');
      await expect(dialog).toHaveCount(0);
      await routes.login.waitForRoute();
      await page.keyboard.press('Escape');
      await routes.main.waitForRoute();
    }
  });

  test('Should go back with Escape', async () => {
    await routes.main.gotoSettings();
    await page.keyboard.press('Escape');
    await routes.main.waitForRoute();

    await page.keyboard.press('Escape');
    await routes.main.waitForRoute();
  });

  test('Should use the rows without a mouse', async () => {
    await showState(stripStates[0]);

    // Rows that don't apply are skipped.
    await page.getByTestId('login-row').focus();
    await page.keyboard.press('Tab');
    await expect(page.getByTestId('wireguard-row')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(page.getByTestId('login-row')).toBeFocused();
    await page.keyboard.press('Enter');
    await routes.login.waitForRoute();
    await page.keyboard.press('Escape');
    await routes.main.waitForRoute();
  });

  test('Should switch each connection on its own', async () => {
    await showState(stripStates[2]);
    const wireGuard = page.getByRole('switch', { name: 'WireGuard' });
    const mullvad = page.getByRole('switch', { name: 'Mullvad' });

    await expect(wireGuard).not.toBeChecked();
    await wireGuard.click();
    await expect(wireGuard).toBeChecked();
    await expect(mullvad).not.toBeChecked();

    await Promise.all([util.ipc.tunnel.connect.expect(), mullvad.click()]);
    await showState(stripStates[4]);
    await Promise.all([util.ipc.tunnel.disconnect.expect(), mullvad.click()]);
  });

  test('Should say that Mullvad was not turned on when the service does not answer', async () => {
    await showState(stripStates[2]);
    await app.evaluate(({ ipcMain }, event) => {
      ipcMain.removeHandler(event);
      ipcMain.handle(event, () => ({ type: 'error', message: 'on purpose' }));
    }, util.ipc.tunnel.connect.eventKey);
    await page.getByRole('switch', { name: 'Mullvad' }).click();
    const slot = page.getByTestId('notice-slot');
    await expect(slot.getByTestId('title')).toHaveText('Mullvad');
    const text = slot.getByText('Mullvad was not turned on: Krtek’s service does not answer.');
    await expect(text).toBeVisible();
    await expectInside(text, slot, 'Mullvad problem');

    // The next try begins without the old message.
    await util.ipc.tunnel.connect.ignore();
    await page.getByRole('switch', { name: 'Mullvad' }).click();
    await expect(text).toHaveCount(0);
  });

  test('Should keep the button to unblock when WireGuard has a problem', async () => {
    await showState(allStates.find(({ name }) => name === 'lockdown mode without an account')!);
    const slot = page.getByTestId('notice-slot');
    await expect(slot.getByTestId('notificationTitle')).toHaveText('BLOCKING INTERNET');

    await util.ipc.privateNetworks.setPolicy.handle({ type: 'error', error: 'failed' });
    await util.ipc.privateNetworks.readPolicy.handle({ reconnected: false });
    await page.getByRole('switch', { name: 'WireGuard' }).click();
    await expect(slot.getByTestId('title')).toHaveText('WireGuard');
    await expectInside(slot.getByRole('button', { name: 'Unblock' }), slot, 'WireGuard problem');
  });
});
