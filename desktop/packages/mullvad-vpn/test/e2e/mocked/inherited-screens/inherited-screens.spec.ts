import { expect, Locator, test } from '@playwright/test';
import fs from 'fs';
import path from 'path';
import { ElectronApplication, Page } from 'playwright';

import { getDefaultSettings } from '../../../../src/main/default-settings';
import { ErrorStateCause, ISettings, Ownership } from '../../../../src/shared/daemon-rpc-types';
import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { createHelpers, MainLayoutHelpers } from '../main-layout/helpers';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';
import { createScreens, devices, findLayoutProblems, Screen, walkWithKeyboard } from './helpers';

// Mullvad's screens in the right column. Set CAPTURE_DIR to also save a picture of each of them.

const captureDirectory = process.env.CAPTURE_DIR;

const windowSizes = [
  { name: '800x640', size: defaultWindowSize },
  { name: '640x480', size: minWindowSize },
];

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;
let screens: Screen[];

const startup = async () => {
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

  test('Should be usable with only the keyboard', async () => {
    test.setTimeout(180_000);
    await helpers.setWindowSize(minWindowSize);

    const problems: Record<string, string[]> = {};
    for (const screen of screens) {
      await screen.open();
      const { reached, problems: found } = await walkWithKeyboard(page, helpers.waitForTransitions);
      // The changelog is only text.
      if (reached.length === 0 && screen.name !== 'changelog') {
        found.push('no control can be reached');
      }
      if (found.length > 0) {
        problems[screen.name] = found;
      }
      await routes.vpnSettings.goBackToRoute(RoutePath.main);
    }

    expect(problems).toEqual({});
  });
});

test.describe('Inherited screens with settings', () => {
  test.beforeAll(startup);

  test.afterAll(async () => {
    await util?.closePage();
  });

  test.afterEach(async () => {
    await routes.vpnSettings.goBackToRoute(RoutePath.main);
  });

  const open = async (name: string) => {
    await screens.find((screen) => screen.name === name)!.open();
  };

  const longName = 'A name that is much longer than it needs to be, but still allowed';

  const expectToFit = async (name: string) => {
    for (const { name: sizeName, size } of windowSizes) {
      await helpers.setWindowSize(size);
      await helpers.waitForTransitions();
      await capture(`${sizeName}-${name}`);
      expect(await findLayoutProblems(page), `${name} at ${sizeName}`).toEqual([]);
    }
  };

  test('Should fit locations with lists, filters and multihop', async () => {
    const settings = getDefaultSettings();
    if ('normal' in settings.relaySettings) {
      settings.relaySettings.normal.ownership = Ownership.mullvadOwned;
      settings.relaySettings.normal.providers = ['mullvad'];
      settings.relaySettings.normal.wireguardConstraints.multihop = 'always';
    }
    settings.customLists = [
      { id: '1', name: longName.slice(0, 30), locations: [{ country: 'se' }] },
      { id: '2', name: 'Empty list', locations: [] },
    ];
    settings.recents = { entries: [], exits: [{ country: 'se', city: 'got' }] };
    await setSettings(settings);

    await open('select-location');
    await routes.selectLocation.toggleAccordion('Sweden');
    await routes.selectLocation.toggleAccordion('Gothenburg');
    await expectToFit('select-location-expanded');

    await page.getByRole('button', { name: 'Open select location menu' }).click();
    await expect(page.getByText('Multihop mode')).toBeVisible();
    await expectToFit('select-location-menu');
    await page.keyboard.press('Escape');
  });

  test('Should fit custom DNS servers and content blockers', async () => {
    const settings = getDefaultSettings();
    settings.tunnelOptions.dns.state = 'custom';
    settings.tunnelOptions.dns.customOptions.addresses = ['192.0.2.53', '2001:db8:1234:5678::5353'];
    await setSettings(settings);

    await open('vpn-settings');
    const lastServer = page.getByRole('button', { name: '2001:db8:1234:5678::5353' });
    await expect(lastServer).toBeVisible();
    await lastServer.scrollIntoViewIfNeeded();
    await expectToFit('vpn-settings-custom-dns');
  });

  test('Should fit an open menu and a long name of an API access method', async () => {
    const settings = getDefaultSettings();
    settings.apiAccessMethods.custom = [
      {
        id: '1',
        name: longName,
        enabled: true,
        type: 'socks5-remote',
        ip: '192.0.2.1',
        port: 1080,
      },
    ];
    await setSettings(settings);

    await open('api-access');
    await page.getByTestId('access-method').first().getByRole('button').last().click();
    await expect(page.getByRole('button', { name: 'Test', exact: true })).toBeVisible();
    await expectToFit('api-access-menu');
    await page.keyboard.press('Escape');

    const information = page.getByTestId('access-method').getByLabel('More information');
    await information.first().click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await expectToFit('api-access-information');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).not.toBeVisible();
  });
});

test.describe('Account screens', () => {
  test.beforeAll(startup);

  test.afterAll(async () => {
    await util?.closePage();
  });

  const expectToFit = async (name: string) => {
    for (const { name: sizeName, size } of windowSizes) {
      await helpers.setWindowSize(size);
      await helpers.waitForTransitions();
      await capture(`${sizeName}-${name}`);
      expect(await findLayoutProblems(page), `${name} at ${sizeName}`).toEqual([]);
    }
  };

  test('Should fit when time is added', async () => {
    await helpers.setAccount('logged-out');
    await util.ipc.accountHistory[''].notify('1234567890124821');
    await routes.main.gotoLogin();
    await expectToFit('login');
    await page.getByTestId('back-button').click();

    await helpers.setAccount('out-of-time');
    await routes.main.gotoAddTime();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Out of time');
    await expectToFit('add-time');
    await routes.expired.gotoRedeemVoucher();
    await expectToFit('redeem-voucher');

    await util.ipc.account.submitVoucher.handle({
      type: 'success',
      newExpiry: '2027-12-01T12:00:00Z',
      secondsAdded: 30 * 24 * 60 * 60,
    });
    await routes.redeemVoucher.fillVoucherInput('ABCDABCDABCDABCD');
    await page.getByRole('button', { name: 'Redeem', exact: true }).click();
    await expect(page.getByText('Voucher was successfully redeemed')).toBeVisible();
    await expectToFit('voucher-redeemed');
  });

  test('Should fit when an account is new', async () => {
    await helpers.setAccount('logged-out');
    await util.ipc.accountHistory[''].notify(undefined);
    await routes.vpnSettings.goBackToRoute(RoutePath.main);
    await routes.main.gotoLogin();
    await util.ipc.account.create.handle('1234123412341234');
    await routes.login.createNewAccount();
    await helpers.setAccount('out-of-time');
    await routes.expired.waitForRoute();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Congrats!');
    await expectToFit('new-account');

    await util.ipc.account[''].notify({
      expiry: new Date(Date.now() + 30 * 24 * 60 * 60 * 1000).toISOString(),
    });
    await routes.timeAdded.waitForRoute();
    await expectToFit('time-added');
    await routes.timeAdded.gotoNext();
    await routes.setupFinished.waitForRoute();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('You’re all set!');
    await expectToFit('setup-finished');
    await routes.setupFinished.startUsingTheApp();
  });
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

  const footerError = () => page.getByTestId('page-footer').getByRole('alert');

  // The other errors are there too, but hidden, to keep the room for them.
  const expectFooterError = (text: string) =>
    expect(footerError()).toHaveText(text, { useInnerText: true });

  const fillApiMethod = async () => {
    await page.getByPlaceholder('Enter name').fill('Test');
    await page.getByPlaceholder('Enter IP').fill('192.0.2.1');
    await page.getByPlaceholder('Enter port').fill('443');
  };

  const leaveWithoutSaving = async () => {
    await page.getByTestId('back-button').click();
    await page.getByRole('dialog').getByRole('button', { name: 'Discard' }).click();
    await util.expectRoute(RoutePath.apiAccessMethods);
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
    // The list of servers in between closes a moment after the switch is disabled.
    await expect.poll(() => getTop(ipv6)).toBe(ipv6Top);
  });

  test('Should not move the rows of app info when an update is found', async () => {
    await open('app-info');
    const changelog = page.getByRole('button', { name: 'What’s new' });
    const report = page.getByTestId('page-column').getByText('Report a problem');
    const beta = page.getByRole('switch', { name: 'Beta program' });
    const tops = [await getTop(changelog), await getTop(report), await getTop(beta)];

    await util.ipc.upgradeVersion[''].notify({
      supported: true,
      suggestedUpgrade: { version: '2100.1', changelog: [] },
    });
    await expect(page.getByText('2100.1')).toBeVisible();
    expect([await getTop(changelog), await getTop(report), await getTop(beta)]).toEqual(tops);

    await util.ipc.upgradeVersion[''].notify({ supported: true, suggestedUpgrade: undefined });
  });

  test('Should keep the buttons of a form in place when a value is wrong', async () => {
    await open('api-access-add');
    const add = page.getByRole('button', { name: 'Add', exact: true });
    const port = page.getByPlaceholder('Enter port');
    // The focus scrolls it into view, so that has to happen first.
    await port.focus();
    const tops = [await getTop(add), await getTop(port)];

    await page.getByPlaceholder('Enter IP').fill('not an address');
    await expect(page.getByText('Please enter a valid IPv4 or IPv6 address.')).toBeVisible();
    expect([await getTop(add), await getTop(port)]).toEqual(tops);
    await expectFooterError('Please enter a valid IPv4 or IPv6 address.');
    await expect(footerError()).toBeInViewport({ ratio: 1 });
    await capture('640x480-api-access-add-error');

    // The latest one is shown, and then what is still wrong.
    await port.fill('99999');
    await expectFooterError('Please enter a valid remote server port.');
    expect([await getTop(add), await getTop(port)]).toEqual(tops);
    await port.fill('443');
    await expectFooterError('Please enter a valid IPv4 or IPv6 address.');
    await page.getByPlaceholder('Enter IP').fill('192.0.2.1');
    await expectFooterError('');
    expect([await getTop(add), await getTop(port)]).toEqual(tops);
    await leaveWithoutSaving();
  });

  test('Should show every error of an API method above the buttons', async () => {
    const settings = getDefaultSettings();
    settings.apiAccessMethods.custom = [
      {
        id: '3',
        name: 'Taken',
        enabled: true,
        type: 'socks5-remote',
        ip: '192.0.2.1',
        port: 1080,
      },
    ];
    await setSettings(settings);
    await open('api-access-add');
    await page.getByPlaceholder('Enter name').fill('Taken');
    await expectFooterError('Please select a name for the access method not already in use.');
    await expect(footerError()).toBeInViewport({ ratio: 1 });
    expect(await findLayoutProblems(page)).toEqual([]);
    await page.getByPlaceholder('Enter name').fill('Free');
    await expectFooterError('');

    await page.getByRole('listbox').first().focus();
    await page.keyboard.press('End');
    await expect(page.getByText('Local SOCKS5 server')).toBeVisible();
    const localPort = page.getByPlaceholder('Enter port').first();
    await localPort.fill('99999');
    await expect(localPort).toHaveValue('99999');
    await expectFooterError('Please enter a valid localhost port.');
    await leaveWithoutSaving();
    await setSettings({});
  });

  test('Should ask before changes to an API method are lost', async () => {
    const question = page.getByRole('dialog', { name: 'Discard changes?' });
    const name = page.getByPlaceholder('Enter name');

    // There is nothing to lose yet.
    await open('api-access-add');
    await helpers.waitForTransitions();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await util.expectRoute(RoutePath.apiAccessMethods);

    await page.getByRole('button', { name: 'Add', exact: true }).click();
    await name.fill('Test');
    await name.fill('');
    await page.getByPlaceholder('Enter IP').fill('not an address');

    const waysOut = [
      () => page.getByTestId('page-footer').getByRole('button', { name: 'Cancel' }).click(),
      () => page.getByTestId('back-button').click(),
      () => page.getByTestId('settings-button').click(),
      () => page.keyboard.press('Escape'),
    ];
    for (const leave of waysOut) {
      await leave();
      await expect(question).toBeVisible();
      await capture('640x480-api-access-discard');
      await question.getByRole('button', { name: 'Keep editing' }).click();
      await expect(question).not.toBeVisible();
      await expect(page.getByPlaceholder('Enter IP')).toHaveValue('not an address');
    }

    // Without changes again.
    await page.getByPlaceholder('Enter IP').fill('');
    await page.getByTestId('back-button').click();
    await util.expectRoute(RoutePath.apiAccessMethods);

    await page.getByRole('button', { name: 'Add', exact: true }).click();
    await name.fill('Test');
    await page.getByTestId('back-button').click();
    await question.getByRole('button', { name: 'Discard' }).click();
    await util.expectRoute(RoutePath.apiAccessMethods);
  });

  test('Should save an API method without asking', async () => {
    await util.ipc.settings.testCustomApiAccessMethod.handle(true);
    await util.ipc.settings.addApiAccessMethod.handle('4');
    await open('api-access-add');
    await fillApiMethod();
    await page.getByRole('button', { name: 'Add', exact: true }).click();
    await util.expectRoute(RoutePath.apiAccessMethods);
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });

  test('Should keep the buttons in place when the test of an API method fails', async () => {
    type FailTest = { failTest: () => void };
    await app.evaluate(({ ipcMain }, event) => {
      ipcMain.removeHandler(event);
      ipcMain.handle(event, () => {
        return new Promise((resolve) => {
          (globalThis as unknown as FailTest).failTest = () =>
            resolve({ type: 'success', value: false });
        });
      });
    }, util.ipc.settings.testCustomApiAccessMethod.eventKey);

    await open('api-access-add');
    await fillApiMethod();
    await page.getByRole('button', { name: 'Add', exact: true }).click();

    const dialog = page.getByRole('dialog');
    const cancel = dialog.getByRole('button', { name: 'Cancel' });
    const save = dialog.getByRole('button', { name: 'Save' });
    await expect(dialog.getByText('Testing method...')).toBeVisible();
    await expect(save).toBeDisabled();
    await helpers.waitForTransitions();
    const places = [await cancel.boundingBox(), await save.boundingBox()];
    await cancel.focus();
    await capture('640x480-api-access-testing');

    await app.evaluate(() => (globalThis as unknown as FailTest).failTest());
    await expect(dialog.getByText('API unreachable, add anyway?')).toBeVisible();
    await expect(save).toBeEnabled();
    await expect(cancel).toBeFocused();
    await helpers.waitForTransitions();
    expect([await cancel.boundingBox(), await save.boundingBox()]).toEqual(places);
    await capture('640x480-api-access-unreachable');

    await cancel.click();
    await expect(dialog).not.toBeVisible();
    await leaveWithoutSaving();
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

  test('Should line up the title with Back', async () => {
    for (const { size } of windowSizes) {
      await helpers.setWindowSize(size);
      await open('vpn-settings');
      const title = (await page.getByRole('heading', { level: 1 }).boundingBox())!;
      const back = (await page.getByTestId('back-button').boundingBox())!;
      const difference = title.y + title.height / 2 - (back.y + back.height / 2);
      expect(Math.abs(difference)).toBeLessThanOrEqual(0.5);
      await routes.vpnSettings.goBackToRoute(RoutePath.main);
    }
  });

  test('Should keep every control of login in place', async () => {
    await helpers.setAccount('logged-out');
    await util.ipc.accountHistory[''].notify('1234567890124821');
    await routes.main.gotoLogin();

    const { loginInput, loginButton, createNewAccountButton, header } = routes.login.selectors;
    const controls = [
      loginInput(),
      page.getByRole('button', { name: 'Hide account number' }),
      page.getByRole('button', { name: 'Login with account number' }),
      page.getByRole('button', { name: 'Forget account number' }),
      loginButton(),
      createNewAccountButton(),
    ];
    const measure = async () => {
      await helpers.waitForTransitions();
      return Promise.all(controls.map(getTop));
    };
    const tops = await measure();
    expect(await findLayoutProblems(page)).toEqual([]);
    await capture('640x480-login');

    await util.ipc.account.login.handle({ type: 'error', error: 'invalid-account' });
    await routes.login.fillAccountNumber('1234567890123456');
    await routes.login.loginByPressingEnter();
    await expect(header()).toHaveText('Login failed');
    await expect(page.getByText('Invalid account number')).toBeVisible();
    expect(await measure()).toEqual(tops);
    await capture('640x480-login-failed');

    await util.ipc.account.login.ignore();
    await loginButton().click();
    await expect(header()).toHaveText('Logging in...');
    expect(await measure()).toEqual(tops);
    await capture('640x480-login-waiting');

    await helpers.setAccount('logged-out');
    await expect(loginInput()).toBeEnabled();
    await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: true });
    const slot = page.getByTestId('notice-slot');
    const unblock = page.getByRole('button', { name: 'Unblock' });
    await expect(slot.getByTestId('notice-text')).toHaveText(
      'Turn off Lockdown mode, or log in and turn on Mullvad, to unblock the internet.',
    );
    await expect(slot.getByRole('button', { name: 'Unblock' })).toBeInViewport({ ratio: 1 });
    // Notices are only in the left column.
    await expect(unblock).toHaveCount(1);
    await expect(page.getByTestId('page-column').getByText('Lockdown mode')).toHaveCount(0);
    expect(await measure()).toEqual(tops);
    await capture('640x480-login-blocked');

    const [turnedOn] = await Promise.all([
      util.ipc.settings.setLockdownMode.expect(),
      unblock.click(),
    ]);
    expect(turnedOn).toBe(false);

    await util.ipc.tunnel[''].notify({
      state: 'error',
      details: { cause: ErrorStateCause.isOffline },
    });
    await Promise.all([util.ipc.tunnel.disconnect.expect(), unblock.click()]);
    await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: false });
    await expect(unblock).toHaveCount(0);
  });

  test('Should hide and show the typed account number', async () => {
    await helpers.setAccount('logged-out');
    await routes.main.gotoLogin();
    const input = routes.login.selectors.loginInput();
    await routes.login.fillAccountNumber('1234567890123456');
    await expect(input).toHaveCSS('-webkit-text-security', 'none');
    await page.getByRole('button', { name: 'Hide account number' }).click();
    await expect(input).toHaveCSS('-webkit-text-security', 'disc');
    await page.getByRole('button', { name: 'Show account number' }).click();
    await expect(input).toHaveCSS('-webkit-text-security', 'none');
  });

  test('Should put the button that changes nothing first in a dialog', async () => {
    await helpers.setAccount('logged-out');
    await util.ipc.accountHistory[''].notify('1234567890124821');
    await routes.main.gotoLogin();
    await routes.login.clearAccountHistory();

    const dialog = page.getByRole('dialog');
    const buttons = dialog.getByRole('button');
    await expect(buttons).toHaveText(['Cancel', 'Remove']);
    await helpers.waitForTransitions();
    const [cancel, remove] = await Promise.all([
      buttons.first().boundingBox(),
      buttons.last().boundingBox(),
    ]);
    expect(cancel!.y).toBe(remove!.y);
    expect(cancel!.width).toBeCloseTo(remove!.width, 0);
    expect(cancel!.x).toBeLessThan(remove!.x);
    await capture('640x480-login-forget');

    await page.keyboard.press('Escape');
    await expect(dialog).not.toBeVisible();
    await routes.login.waitForRoute();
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
