import { expect, test } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import { getDefaultSettings } from '../../../../src/main/default-settings';
import { WireGuardTunnel } from '../../../../src/shared/private-networks/types';
import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { createHelpers, MainLayoutHelpers } from '../main-layout/helpers';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';
import { getSettings, setPolicy, tunnel } from './helpers';

const NEEDS_ACCOUNT = ['mullvad-settings', 'daita', 'multihop', 'split-tunneling'];

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;

const row = (id: string) => page.getByTestId(`settings-row-${id}`);
const quitButton = () => page.getByTestId('quit-button');

test.describe('Settings overview', () => {
  test.beforeEach(async () => {
    ({ app, page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    helpers = createHelpers(app, page, util);
    await routes.main.waitForRoute();
    await routes.main.gotoSettings();
  });

  test.afterEach(async () => {
    await util?.closePage();
  });

  const measureRows = async () => {
    await helpers.waitForTransitions();
    return page.evaluate(() =>
      Array.from(document.querySelectorAll('[data-testid^="settings-row-"]')).map((row) => {
        const { x, y, width, height } = row.getBoundingClientRect();
        return { id: row.getAttribute('data-testid'), x, y, width, height };
      }),
    );
  };

  const saveTunnel = async (change: Partial<WireGuardTunnel>) => {
    const { localNetworkAccess } = await getSettings(page);
    await setPolicy(page, { ...localNetworkAccess, tunnels: [{ ...tunnel, ...change }] });
  };

  for (const { name, size } of [
    { name: 'default', size: defaultWindowSize },
    { name: 'smallest', size: minWindowSize },
  ]) {
    test(`Should keep every row in place in the ${name} window`, async () => {
      await helpers.setWindowSize(size);
      const expected = await measureRows();
      expect(expected).toHaveLength(16);

      await helpers.setAccount('logged-out');
      await expect(row('daita')).toBeDisabled();
      expect(await measureRows()).toEqual(expected);

      await helpers.setAccount('removed');
      expect(await measureRows()).toEqual(expected);

      await helpers.setAccount('out-of-time');
      await expect(row('daita')).toBeEnabled();
      expect(await measureRows()).toEqual(expected);

      await saveTunnel({ enabled: true });
      await expect(row('wireguard-settings')).toContainText('On');
      expect(await measureRows()).toEqual(expected);

      // Nothing sticks out to the side.
      const main = page.getByTestId('page-column').locator('main');
      expect(await main.evaluate((main) => main.scrollWidth - main.clientWidth)).toBe(0);
      const titles = page.getByTestId('page-column').getByTestId('row-title');
      for (const title of await titles.all()) {
        expect(
          await title.evaluate((title) => title.scrollWidth - title.clientWidth),
          (await title.textContent()) ?? '',
        ).toBeLessThanOrEqual(0);
      }
    });
  }

  test('Should dim what needs an account and leave the rest usable', async () => {
    await helpers.setAccount('logged-out');
    for (const id of NEEDS_ACCOUNT) {
      await expect(row(id)).toBeDisabled();
    }
    for (const id of ['api-access', 'wireguard-settings', 'split-dns', 'local-network-sharing']) {
      await expect(row(id)).toBeEnabled();
    }

    // Rows that are dimmed are skipped by the keyboard as well.
    await page.getByRole('heading', { name: 'Settings', exact: true }).focus();
    await page.keyboard.press('Tab');
    await expect(row('api-access')).toBeFocused();
  });

  test('Should open the page of each row and come back', async () => {
    await util.ipc.splitTunneling.getSupported.handle(true);
    await util.ipc.linuxSplitTunneling.getApplications.handle([]);
    await util.ipc.splitTunneling.getApplications.handle({ fromCache: false, applications: [] });
    await util.ipc.macOsSplitTunneling.needFullDiskPermissions.handle(false);
    const pages: Array<[string, RoutePath]> = [
      ['mullvad-settings', RoutePath.vpnSettings],
      ['daita', RoutePath.daitaSettings],
      ['multihop', RoutePath.multihopSettings],
      ['api-access', RoutePath.apiAccessMethods],
      ['wireguard-settings', RoutePath.wireGuardSettings],
      ['split-dns', RoutePath.splitDns],
      ['split-tunneling', RoutePath.splitTunneling],
      ['local-network-sharing', RoutePath.localNetworkSharing],
      ['auto-connect', RoutePath.autoConnect],
      ['ping', RoutePath.ping],
      ['dns-check', RoutePath.dnsCheck],
      ['user-interface-settings', RoutePath.userInterfaceSettings],
      ['app-info', RoutePath.appInfo],
      ['privacy-policy', RoutePath.privacyPolicy],
    ];
    for (const [id, route] of pages) {
      await row(id).click();
      await util.expectRoute(route);
      await page.getByTestId('back-button').click();
      await util.expectRoute(RoutePath.settings);
    }
  });

  test('Should not have the settings with a page of their own twice', async () => {
    await row('mullvad-settings').click();
    await util.expectRoute(RoutePath.vpnSettings);
    await expect(page.getByRole('switch', { name: 'Launch app on start-up' })).toBeVisible();
    for (const name of ['Auto-connect', 'Lockdown mode', 'Local network sharing']) {
      await expect(page.getByRole('switch', { name })).toHaveCount(0);
    }
  });

  test('Should open support in the browser', async () => {
    const [issue] = await Promise.all([
      util.ipc.app.openUrl.expect(),
      row('report-a-problem').click(),
    ]);
    expect(issue).toBe('https://github.com/atmosphera-dev/krtek/issues/new');

    const [guide] = await Promise.all([
      util.ipc.app.openUrl.expect(),
      row('faqs-and-guides').click(),
    ]);
    expect(guide).toBe('https://github.com/atmosphera-dev/krtek/wiki');
    await util.expectRoute(RoutePath.settings);
  });

  test('Should link to both privacy policies', async () => {
    await row('privacy-policy').click();
    await expect(page.getByTestId('privacy-policy')).toContainText('Krtek does not track');
    await expect(page.getByTestId('privacy-policy')).not.toContainText('Android');

    const [policy] = await Promise.all([
      util.ipc.app.openUrl.expect(),
      page.getByRole('button', { name: 'Mullvad\u2019s privacy policy' }).click(),
    ]);
    expect(policy).toBe('https://mullvad.net/help/privacy-policy/');
  });

  test('Should quit when nothing is connected', async () => {
    await expect(quitButton()).toHaveText('Quit');
    await Promise.all([util.ipc.app.quit.expect(), quitButton().click()]);
  });

  test('Should turn off WireGuard before quitting', async () => {
    await saveTunnel({ enabled: true });
    await expect(quitButton()).toHaveText('Disconnect & quit');

    await Promise.all([util.ipc.app.quit.expect(), quitButton().click()]);
    const { localNetworkAccess } = await getSettings(page);
    expect(localNetworkAccess.tunnels).toMatchObject([{ enabled: false }]);
  });

  test('Should not promise to turn off WireGuard when its settings can not be changed', async () => {
    await saveTunnel({ enabled: true });
    await util.ipc.settings[''].notify({
      ...getDefaultSettings(),
      localNetworkAccess: 'unreadable',
    });
    await expect(quitButton()).toHaveText('Quit');
    await Promise.all([util.ipc.app.quit.expect(), quitButton().click()]);
  });

  test('Should turn off WireGuard beside damaged split DNS', async () => {
    const { localNetworkAccess } = await getSettings(page);
    await setPolicy(page, {
      ...localNetworkAccess,
      tunnels: [{ ...tunnel, enabled: true }],
      // Without a domain and a server this is not valid.
      splitDns: { enabled: true, suffixes: [] },
    });
    await expect(row('split-dns')).toContainText('Needs attention');
    await expect(quitButton()).toHaveText('Disconnect & quit');
    await Promise.all([util.ipc.app.quit.expect(), quitButton().click()]);
    const saved = await getSettings(page);
    expect(saved.localNetworkAccess.tunnels).toMatchObject([{ enabled: false }]);
  });

  test('Should quit without a daemon', async () => {
    await saveTunnel({ enabled: true });
    await util.ipc.daemon.disconnected.notify();
    await util.expectRoute(RoutePath.launch);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await util.expectRoute(RoutePath.settings);

    await expect(quitButton()).toHaveText('Quit');
    await Promise.all([util.ipc.app.quit.expect(), quitButton().click()]);
  });

  test('Should not quit when WireGuard could not be turned off', async () => {
    await saveTunnel({ enabled: true });
    await util.ipc.privateNetworks.setPolicy.handle({ type: 'error', error: 'failed' });

    await quitButton().scrollIntoViewIfNeeded();
    const before = await quitButton().boundingBox();
    await app.evaluate(({ ipcMain }, event) => {
      ipcMain.on(event, () => Object.assign(globalThis, { hasQuit: true }));
    }, util.ipc.app.quit.eventKey);
    await quitButton().click();
    await expect(page.getByTestId('page-column').getByRole('alert')).not.toBeEmpty();
    await expect(quitButton()).toBeEnabled();
    await helpers.waitForTransitions();
    expect(await quitButton().boundingBox()).toEqual(before);
    expect(await app.evaluate(() => 'hasQuit' in globalThis)).toBe(false);
  });
});

test.describe('Auto-connect and Lockdown mode', () => {
  test.beforeEach(async () => {
    ({ app, page, util } = await startMockedApp());
    routes = new RoutesObjectModel(page, util);
    helpers = createHelpers(app, page, util);
    await routes.main.waitForRoute();
    await routes.main.gotoSettings();
    await row('auto-connect').click();
    await util.expectRoute(RoutePath.autoConnect);
  });

  test.afterEach(async () => {
    await util?.closePage();
  });

  const autoConnect = () => page.getByRole('switch', { name: 'Auto-connect' });
  const lockdownMode = () => page.getByRole('switch', { name: 'Lockdown mode' });

  test('Should turn on auto-connect only with an account', async () => {
    const [value] = await Promise.all([
      util.ipc.guiSettings.setAutoConnect.expect(),
      autoConnect().click(),
    ]);
    expect(value).toBe(true);

    const before = await lockdownMode().boundingBox();
    await helpers.setAccount('logged-out');
    await expect(autoConnect()).toBeDisabled();
    await expect(lockdownMode()).toBeEnabled();
    await helpers.waitForTransitions();
    expect(await lockdownMode().boundingBox()).toEqual(before);
  });

  test('Should be where the notice about Lockdown mode leads', async () => {
    await page.keyboard.press('Escape');
    await util.expectRoute(RoutePath.settings);
    await util.ipc.tunnel[''].notify({ state: 'disconnected', lockedDown: true });
    await page.getByTestId('notice-slot').getByRole('link', { name: 'Lockdown mode' }).click();
    await util.expectRoute(RoutePath.autoConnect);
    await expect(lockdownMode()).toBeVisible();
  });

  test('Should ask before turning on Lockdown mode, also without an account', async () => {
    await helpers.setAccount('logged-out');

    await lockdownMode().click();
    await page.getByRole('dialog').getByRole('button', { name: 'Back' }).click();
    await expect(lockdownMode()).not.toBeChecked();

    await lockdownMode().click();
    const [value] = await Promise.all([
      util.ipc.settings.setLockdownMode.expect(),
      page.getByRole('dialog').getByRole('button', { name: 'Enable anyway' }).click(),
    ]);
    expect(value).toBe(true);
  });

  test('Should explain Lockdown mode', async () => {
    await page.getByRole('button', { name: 'More information' }).click();
    await expect(page.getByRole('dialog')).toContainText('Kill Switch');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await util.expectRoute(RoutePath.autoConnect);
  });
});
