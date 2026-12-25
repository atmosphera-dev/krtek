import { expect, Locator, test } from '@playwright/test';
import fs from 'fs';
import path from 'path';
import { Page } from 'playwright';

import { getDefaultSettings } from '../../../../src/main/default-settings';
import { ISettings } from '../../../../src/shared/daemon-rpc-types';
import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { createHelpers, MainLayoutHelpers } from '../main-layout/helpers';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';
import { createScreens, devices, findLayoutProblems, Screen } from './helpers';

// Mullvad's screens in the right column. Set CAPTURE_DIR to also save a picture of each of them.

const captureDirectory = process.env.CAPTURE_DIR;

const windowSizes = [
  { name: '800x640', size: defaultWindowSize },
  { name: '640x480', size: minWindowSize },
];

let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;
let screens: Screen[];

const startup = async () => {
  let app;
  ({ app, page, util } = await startMockedApp());
  routes = new RoutesObjectModel(page, util);
  helpers = createHelpers(app, page, util);
  const { mockData, screens: allScreens } = createScreens(page, routes, util);
  screens = allScreens;
  await mockData();
  await util.expectRoute(RoutePath.main);
  await page.evaluate(() => document.fonts.ready);
};

const capture = async (name: string) => {
  if (captureDirectory) {
    fs.mkdirSync(captureDirectory, { recursive: true });
    await page.mouse.move(1, 1);
    await helpers.waitForTransitions();
    await page.screenshot({ path: path.join(captureDirectory, `${name}.png`) });
  }
};

const setSettings = async (settings: Partial<ISettings>) => {
  await util.ipc.settings[''].notify({ ...getDefaultSettings(), ...settings });
};

const getTop = async (locator: Locator) => (await locator.boundingBox())!.y;

test.describe('Inherited screens', () => {
  test.beforeAll(startup);

  test.afterAll(async () => {
    await util?.closePage();
  });

  for (const { name: sizeName, size } of windowSizes) {
    test(`Should fit in the right column at ${sizeName}`, async () => {
      test.setTimeout(180_000);
      await helpers.setWindowSize(size);

      const problems: Record<string, string[]> = {};
      for (const screen of screens) {
        await screen.open();
        await helpers.waitForTransitions();

        const found = await findLayoutProblems(page);
        if (found.length > 0) {
          problems[screen.name] = found;
        }
        await capture(`${sizeName}-${screen.name}`);
        await routes.vpnSettings.goBackToRoute(RoutePath.main);
      }

      expect(problems).toEqual({});
    });
  }
});

test.describe('Inherited screens stay in place', () => {
  test.beforeAll(async () => {
    await startup();
    await helpers.setWindowSize(minWindowSize);
  });

  test.afterAll(async () => {
    await util?.closePage();
  });

  test.afterEach(async () => {
    await routes.vpnSettings.goBackToRoute(RoutePath.main);
  });

  const open = async (name: string) => {
    await screens.find((screen) => screen.name === name)!.open();
  };

  test('Should not move the DNS switches when one of them changes the other', async () => {
    await open('vpn-settings');
    const customDns = page.getByRole('switch', { name: 'Use custom DNS server' });
    const ipv6 = page.getByRole('switch', { name: 'In-tunnel IPv6' });
    const { dns } = getDefaultSettings().tunnelOptions;
    const setDns = (changes: Partial<typeof dns>) =>
      setSettings({
        tunnelOptions: { ...getDefaultSettings().tunnelOptions, dns: { ...dns, ...changes } },
      });

    await setDns({ state: 'default' });
    const customDnsTop = await getTop(customDns);
    const ipv6Top = await getTop(ipv6);

    // Without a server there is nothing to list, so only the texts can change.
    await setDns({ state: 'custom' });
    await expect(customDns).toBeChecked();
    expect(await getTop(customDns)).toBe(customDnsTop);

    await setDns({ state: 'default', defaultOptions: { ...dns.defaultOptions, blockAds: true } });
    await expect(customDns).toBeDisabled();
    expect(await getTop(customDns)).toBe(customDnsTop);
    expect(await getTop(ipv6)).toBe(ipv6Top);
  });

  test('Should not move the rows of app info when an update is found', async () => {
    await open('app-info');
    const changelog = page.getByRole('button', { name: 'What’s new' });
    const beta = page.getByRole('switch', { name: 'Beta program' });
    const tops = [await getTop(changelog), await getTop(beta)];

    await util.ipc.upgradeVersion[''].notify({
      supported: true,
      suggestedUpgrade: { version: '2100.1', changelog: [] },
    });
    await expect(page.getByText('2100.1')).toBeVisible();
    expect([await getTop(changelog), await getTop(beta)]).toEqual(tops);

    await util.ipc.upgradeVersion[''].notify({ supported: true, suggestedUpgrade: undefined });
  });

  test('Should keep the buttons of a form in place when a value is wrong', async () => {
    await open('api-access-add');
    const add = page.getByRole('button', { name: 'Add', exact: true });
    const port = page.getByPlaceholder('Enter port');
    const tops = [await getTop(add), await getTop(port)];

    await page.getByPlaceholder('Enter IP').fill('not an address');
    await expect(page.getByText('Please enter a valid IPv4 or IPv6 address.')).toBeVisible();
    expect([await getTop(add), await getTop(port)]).toEqual(tops);
    await capture('640x480-api-access-add-error');
  });

  test('Should keep the buttons for adding time in place', async () => {
    await helpers.setAccount('out-of-time');
    await routes.main.gotoAddTime();
    expect(await findLayoutProblems(page)).toEqual([]);
    await capture('640x480-add-time');

    await routes.expired.gotoRedeemVoucher();
    const redeem = page.getByRole('button', { name: 'Redeem', exact: true });
    await routes.redeemVoucher.fillVoucherInput('1234123412341234');
    const top = await getTop(redeem);
    await util.ipc.account.submitVoucher.handle({ type: 'invalid' });
    await redeem.click();
    await expect(page.getByText('Voucher code is invalid.')).toBeVisible();
    expect(await getTop(redeem)).toBe(top);
    expect(await findLayoutProblems(page)).toEqual([]);
    await capture('640x480-redeem-voucher-invalid');

    await routes.vpnSettings.goBackToRoute(RoutePath.main);
    await helpers.setAccount('logged-in');
  });

  test('Should keep the list in place when enough devices are removed', async () => {
    await helpers.setAccount('logged-out');
    await routes.main.gotoLogin();
    await util.ipc.account.login.handle({ type: 'error', error: 'too-many-devices' });
    await routes.login.fillAccountNumber('1234123412341234');
    await routes.login.loginByPressingEnter();
    await routes.tooManyDevices.waitForRoute();

    const continueButton = page.getByRole('button', { name: 'Continue with login' });
    const firstDevice = page.getByText('Testing Mole').first();
    await expect(continueButton).toBeDisabled();
    const tops = [await getTop(continueButton), await getTop(firstDevice)];
    expect(await findLayoutProblems(page)).toEqual([]);
    await capture('640x480-too-many-devices');

    await util.ipc.account.devices.notify(devices.slice(0, 4));
    await expect(continueButton).toBeEnabled();
    expect([await getTop(continueButton), await getTop(firstDevice)]).toEqual(tops);
    await capture('640x480-too-many-devices-removed');

    // There is also a Back button next to the one that continues.
    await page.getByTestId('back-button').click();
    await util.expectRoute(RoutePath.login);
  });
});
