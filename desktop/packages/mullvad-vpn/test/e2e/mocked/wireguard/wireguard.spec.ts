import { expect, Locator, test } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import {
  CurrentNetwork,
  LocalNetworkAccess,
  WireGuardState,
  WireGuardTunnel,
} from '../../../../src/shared/private-networks/types';
import { wifiNameFromText } from '../../../../src/shared/private-networks/wifi-name';
import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { createHelpers, MainLayoutHelpers } from '../main-layout/helpers';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';

const CANARY = 'cGxlYXNlLWRvLW5vdC1sZWFrLXRoaXMta2V5LWNhbmFyeTA=';
const configuration = `[Interface]
PrivateKey = ${CANARY}
Address = 10.8.0.2/32
DNS = 10.8.0.1

[Peer]
PublicKey = c29tZS1wdWJsaWMta2V5LXRoYXQtaXMtbm90LXNlY3JldDA=
AllowedIPs = 0.0.0.0/0
Endpoint = vpn.example.net:51820`;

const burrow = wifiNameFromText('Burrow')!;
const onBurrow: CurrentNetwork = {
  transport: 'wifi',
  wifiName: burrow,
  addresses: ['192.168.1.23/24'],
};
const onCable: CurrentNetwork = { transport: 'ethernet', addresses: ['192.168.1.40/24'] };

const tunnel: WireGuardTunnel = {
  id: '00000000-0000-0000-0000-000000000001',
  importId: 'first-import',
  enabled: true,
  routeThroughMullvad: false,
  routedPrefixes: ['192.168.0.0/16'],
  conditions: {
    enabled: true,
    mode: 'pause-on-match',
    wifiNames: [burrow],
    cidrs: ['192.168.1.0/24'],
  },
  peerAllowedIps: ['0.0.0.0/0'],
  addresses: ['10.8.0.2/32'],
  endpointHost: 'vpn.example.net',
  endpointPort: 51820,
  dnsServers: ['10.8.0.1'],
  amneziaWg: false,
};

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;
let logged: string[];

test.describe('WireGuard', () => {
  test.beforeEach(async () => {
    ({ app, page, util } = await startMockedApp());
    logged = [];
    page.on('console', (message) => logged.push(message.text()));
    routes = new RoutesObjectModel(page, util);
    helpers = createHelpers(app, page, util);
    await routes.main.waitForRoute();
  });

  test.afterEach(async () => {
    await util?.closePage();
  });

  // On the page. A dialog that is closing is still there for a moment.
  const button = (name: string) =>
    page.getByTestId('page-column').getByRole('button', { name, exact: true });
  const heading = (name: string) => page.getByRole('heading', { name, exact: true });
  const field = (name: string) => page.getByLabel(name, { exact: true });
  const dialog = () => page.locator('dialog[open]');

  const readState = () => page.evaluate(() => window.ipc.state.get());

  // Saves through the fake daemon, so that it knows the same settings as the app.
  const savePolicy = async (change: Partial<LocalNetworkAccess>) => {
    await page.evaluate(async (change) => {
      const policy = window.ipc.state.get().settings.localNetworkAccess as LocalNetworkAccess;
      await window.ipc.privateNetworks.setPolicy({ ...policy, ...change });
    }, change);
  };

  const setStatus = async (state: WireGuardState, network?: CurrentNetwork) => {
    const { privateNetworks } = await readState();
    await util.ipc.privateNetworks[''].notify({
      ...privateNetworks!,
      wireGuardStatus: { revision: 100, state, network },
    });
  };

  const openWireGuard = async () => {
    await page.getByTestId('wireguard-row').click();
    await util.expectRoute(RoutePath.wireGuardSettings);
    await expect(heading('WireGuard settings')).toBeVisible();
  };

  const openDetails = async (change: Partial<WireGuardTunnel> = {}) => {
    await savePolicy({ tunnels: [{ ...tunnel, ...change }] });
    await openWireGuard();
    await expect(page.getByTestId('tunnel-enabled')).toBeVisible();
  };

  // Everything that can be clicked in the window, and where it is.
  const measureControls = async () => {
    await helpers.waitForTransitions();
    return page.evaluate(() =>
      Array.from(document.querySelectorAll('button, input, textarea'), (element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x, y, width, height };
      }),
    );
  };
  const positions = async () =>
    (await measureControls()).map(({ x, y, width, height }) => [x, y, width, height]);

  // The key may not be in the page, in what the app remembers or in its log.
  const expectNoKey = async () => {
    const found = await page.evaluate((key) => {
      const fields = Array.from(document.querySelectorAll<HTMLInputElement>('input, textarea'));
      const places = {
        page: document.documentElement.outerHTML,
        fields: fields.map(({ value }) => value).join(),
        state: JSON.stringify(window.ipc.state.get()),
        storage: JSON.stringify([{ ...localStorage }, { ...sessionStorage }, window.history.state]),
      };
      return Object.entries(places)
        .filter(([, text]) => text.includes(key))
        .map(([place]) => place);
    }, CANARY);
    expect(found).toEqual([]);
    expect(logged.join()).not.toContain(CANARY);
  };

  // Text without a color of its own is black, on a black page.
  const expectNoBlackText = async () => {
    const black = await page.evaluate(() =>
      Array.from(document.querySelectorAll('[data-testid="page-column"] *'))
        .filter((element) =>
          Array.from(element.childNodes).some(
            (node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
          ),
        )
        .filter((element) => {
          const { color } = getComputedStyle(element);
          // Buttons with a bright background have black text.
          return color === 'rgb(0, 0, 0)' && element.closest('footer') === null;
        })
        .map((element) => element.textContent),
    );
    expect(black).toEqual([]);
  };

  const expectNoSidewaysScrolling = async () => {
    const tooWide = await page.evaluate(() =>
      Array.from(document.querySelectorAll('[data-testid="page-column"] *'))
        .filter((element) => element.getBoundingClientRect().right > window.innerWidth + 0.5)
        .map((element) => element.outerHTML.slice(0, 80)),
    );
    expect(tooWide).toEqual([]);
  };

  test.describe('Adding a tunnel', () => {
    test('Should add a pasted configuration', async () => {
      await expect(page.getByTestId('wireguard-row')).toHaveText('Add WireGuard tunnel');
      await openWireGuard();
      await button('Paste configuration or link').click();

      await expect(field('Configuration or Amnezia link')).toBeFocused();
      await expect(button('Review configuration')).toBeDisabled();
      await field('Configuration or Amnezia link').fill(configuration);
      await button('Review configuration').click();

      await expect(heading('Import WireGuard')).toBeVisible();
      await expectNoKey();
      await expect(page.getByText('vpn.example.net:51820')).toBeVisible();
      await expect(page.getByTestId('default-route')).toContainText('0.0.0.0/0');
      await expect(field('Routed range')).toHaveValue('10.8.0.0/24');
      await expect(page.getByText('Suggested from your tunnel address')).toBeVisible();
      await expectNoBlackText();

      await button('Add range').click();
      await expect(field('Routed range').nth(1)).toBeFocused();
      await page.keyboard.type('192.168.0.0/99');
      await expect(button('Save')).toBeDisabled();
      await field('Routed range').nth(1).fill('192.168.0.0/16');
      await button('Save').click();

      await expect(page.getByTestId('routed-ranges')).toHaveText('10.8.0.0/24, 192.168.0.0/16');
      await expect(page.getByTestId('tunnel-enabled')).not.toBeChecked();
      await expect(page.getByTestId('tunnel-enabled')).toContainText('Off');
      await expectNoKey();

      await page.getByTestId('back-button').click();
      await routes.main.waitForRoute();
      await expect(page.getByTestId('wireguard-row')).toContainText('Routed ranges');
    });

    test('Should name the protocol of the tunnel', async () => {
      for (const [text, protocol] of [
        [configuration, 'WireGuard'],
        [configuration.replace('DNS =', 'Jc = 4\nDNS ='), 'AmneziaWG'],
      ]) {
        await openWireGuard();
        await button('Paste configuration or link').click();
        await field('Configuration or Amnezia link').fill(text);
        await button('Review configuration').click();
        await expect(page.getByTestId('protocol')).toHaveText(protocol);
        await button('Save').click();
        await expect(page.getByTestId('tunnel-enabled')).toBeVisible();
        await expect(page.getByTestId('protocol')).toHaveText(protocol);
        await savePolicy({ tunnels: [] });
        await page.keyboard.press('Escape');
        await routes.main.waitForRoute();
      }
    });

    test('Should drop a pasted configuration whichever way the page is left', async () => {
      const ways: Array<[string, () => Promise<void>]> = [
        ['Cancel', () => button('Cancel').click()],
        ['Escape', () => page.keyboard.press('Escape')],
        ['Back', () => page.getByTestId('back-button').click()],
        ['gear', () => page.getByTestId('settings-button').click()],
      ];
      for (const [name, leave] of ways) {
        await openWireGuard();
        await button('Paste configuration or link').click();
        await field('Configuration or Amnezia link').fill(configuration);
        const textArea = await field('Configuration or Amnezia link').elementHandle();
        await leave();
        await expect(field('Configuration or Amnezia link'), name).toHaveCount(0);
        // Not even in an element that is no longer on the page.
        expect(await textArea!.evaluate((element) => (element as HTMLInputElement).value)).toBe('');
        await expectNoKey();

        while (!(await page.getByTestId('wordmark').isVisible())) {
          await page.getByTestId('back-button').click();
          await page.waitForTimeout(100);
        }
        await routes.main.waitForRoute();
      }
    });

    test('Should keep the text when the configuration is wrong', async () => {
      await openWireGuard();
      await button('Paste configuration or link').click();
      await field('Configuration or Amnezia link').fill('[Interface]');
      await button('Review configuration').click();
      await expect(page.getByRole('alert')).toHaveText(
        'Check your WireGuard configuration and try again.',
      );
      await expect(field('Configuration or Amnezia link')).toHaveValue('[Interface]');
      await field('Configuration or Amnezia link').fill(configuration);
      await button('Review configuration').click();
      await expect(heading('Import WireGuard')).toBeVisible();
    });

    test('Should add a tunnel that is entered by hand', async () => {
      await openWireGuard();
      await button('Enter manually').click();
      for (const name of ['Private key', 'Preshared key (optional)']) {
        await expect(field(name)).toHaveAttribute('type', 'password');
        await field(name).fill(CANARY);
      }
      await field('Tunnel addresses').fill('10.8.0.2/32');
      await field('Peer public key').fill('public');
      await field('Allowed IPs').fill('0.0.0.0/0');
      await expect(button('Review configuration')).toBeDisabled();
      await field('Peer endpoint').fill('vpn.example.net:51820');

      // The keys are only in their fields, and not in an attribute of them.
      expect(await page.evaluate(() => document.documentElement.outerHTML)).not.toContain(CANARY);

      await page.getByTestId('back-button').click();
      await expect(dialog()).toContainText('Discard changes?');
      await dialog().getByRole('button', { name: 'Keep editing' }).click();
      await expect(dialog()).toHaveCount(0);

      await button('Review configuration').click();
      await expect(heading('Import WireGuard')).toBeVisible();
      await expectNoKey();
    });

    test('Should read a file, and offer another one if it can not', async () => {
      await util.ipc.privateNetworks.previewImport.handle({
        type: 'error',
        error: 'file-unreadable',
      });
      await util.ipc.app.showOpenDialog.handle({ canceled: true, filePaths: [] });
      await openWireGuard();
      await page.getByRole('button', { name: /^Choose .conf or .vpn file/ }).click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();

      await util.ipc.app.showOpenDialog.handle({ canceled: false, filePaths: ['/home/a.conf'] });
      await page.getByRole('button', { name: /^Choose .conf or .vpn file/ }).click();
      await expect(page.getByRole('alert')).toHaveText(
        'Couldn’t read the file. Choose a .conf or .vpn file.',
      );
      // Choosing no file this time changes nothing.
      await util.ipc.app.showOpenDialog.handle({ canceled: true, filePaths: [] });
      await button('Try again').click();
      await expect(button('Try again')).toBeEnabled();
      await expect(page.getByRole('alert')).toBeVisible();
      await button('Cancel').click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();
    });

    test('Should go from a file straight to the review', async () => {
      await util.ipc.app.showOpenDialog.handle({ canceled: false, filePaths: ['/home/a.conf'] });
      await openWireGuard();
      await page.getByRole('button', { name: /^Choose .conf or .vpn file/ }).click();
      await expect(heading('Import WireGuard')).toBeVisible();

      // Nothing was changed, so there is nothing to ask.
      await button('Cancel').click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();
    });

    test('Should set up split DNS with the tunnel', async () => {
      await openWireGuard();
      await button('Paste configuration or link').click();
      await field('Configuration or Amnezia link').fill(configuration);
      await button('Review configuration').click();
      await page.getByRole('switch', { name: 'Use for Split DNS' }).click();
      await expect(button('Save')).toBeDisabled();
      await field('Domain').fill('home.arpa');
      await expect(field('DNS server IP')).toHaveValue('10.8.0.1');
      await button('Save').click();
      await expect(page.getByTestId('split-dns-row')).toContainText('On');
    });

    test('Should not take changes while it saves', async () => {
      await openWireGuard();
      await button('Paste configuration or link').click();
      await field('Configuration or Amnezia link').fill(configuration);
      await button('Review configuration').click();
      await page.getByRole('switch', { name: 'Use for Split DNS' }).click();
      await field('Domain').fill('home.arpa');
      await app.evaluate(({ ipcMain }, event) => {
        ipcMain.removeHandler(event);
        ipcMain.handle(event, () => new Promise(() => {}));
      }, util.ipc.privateNetworks.confirmImport.eventKey);
      await button('Save').click();
      for (const name of ['Routed range', 'Domain', 'DNS server IP']) {
        await expect(field(name), name).toBeDisabled();
      }
      await expect(page.getByRole('combobox', { name: 'Connection' })).toBeDisabled();
    });

    test('Should say when a review has expired', async () => {
      await openWireGuard();
      await button('Paste configuration or link').click();
      await field('Configuration or Amnezia link').fill(configuration);
      await button('Review configuration').click();
      await util.ipc.privateNetworks.confirmImport.handle({
        type: 'error',
        error: 'preview-expired',
      });
      await button('Save').click();
      await expect(page.getByRole('alert')).toHaveText(
        'This review expired. Cancel and import the configuration again.',
      );
      await expect(button('Save')).toBeDisabled();
      await button('Cancel').click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();
    });

    test('Should stay usable when the daemon can not import', async () => {
      const { privateNetworks } = await readState();
      await util.ipc.privateNetworks[''].notify({
        ...privateNetworks!,
        support: { ...privateNetworks!.support, importTunnel: 'unsupported' },
      });
      await openWireGuard();
      await expect(page.getByText('This is not available in this version yet.')).toHaveCount(1);
      await expect(button('Paste configuration or link')).toBeDisabled();
      await page.keyboard.press('Escape');
      await routes.main.waitForRoute();
    });
  });

  test.describe('Details', () => {
    // The time counts from when this is called.
    const getStates = (): Array<[string, WireGuardState]> => [
      [
        'Connected. Last handshake 5 min ago',
        { type: 'connected', lastHandshake: Date.now() - 5.5 * 60_000 },
      ],
      ['Connecting...', { type: 'connecting' }],
      ['Waiting for Mullvad', { type: 'waiting-for-mullvad' }],
      ['Waiting for network', { type: 'waiting-for-network' }],
      ['Paused on Burrow', { type: 'paused', reason: { type: 'wifi', wifiName: burrow } }],
      ['Couldn’t connect to the WireGuard tunnel.', { type: 'failed' }],
      [
        'The keys of this tunnel are gone or damaged. Import the configuration again.',
        { type: 'keys-unavailable' },
      ],
      ['Connecting...', { type: 'inactive' }],
    ];

    for (const size of [defaultWindowSize, minWindowSize]) {
      test(`Should move nothing when the state changes at ${size.width} wide`, async () => {
        await helpers.setWindowSize(size);
        await openDetails();
        const expected = await positions();
        expect(expected.length).toBeGreaterThan(7);
        for (const [text, state] of getStates()) {
          await setStatus(state, onBurrow);
          await expect(page.getByTestId('tunnel-enabled')).toContainText(text);
          expect(await positions(), text).toEqual(expected);
        }
        await expectNoSidewaysScrolling();
        await expectNoBlackText();
      });
    }

    for (const size of [defaultWindowSize, minWindowSize]) {
      test(`Should say that ranges are not protected at ${size.width} wide`, async () => {
        await helpers.setWindowSize(size);
        await openDetails();
        const scope = page.getByTestId('tunnel-scope');
        await expect(scope).toContainText('its traffic is blocked');
        const expected = await positions();
        const { privateNetworks } = await readState();
        await util.ipc.privateNetworks[''].notify({
          ...privateNetworks!,
          localNetworkStatus: {
            ...privateNetworks!.localNetworkStatus!,
            unprotected: 'interrupted',
          },
        });
        await expect(scope).toContainText('can go out directly');
        const subtitle = page.getByTestId('tunnel-enabled').getByTestId('row-subtitle');
        await expect(subtitle).toHaveText('Not protected');
        await expect(subtitle).toHaveCSS('color', 'rgb(242, 167, 154)');
        expect(await positions()).toEqual(expected);
      });
    }

    test('Should say which ranges are only blocked', async () => {
      const peerAllowedIps = ['10.8.0.0/16'];
      await openDetails({ peerAllowedIps, routedPrefixes: ['10.8.0.0/24', '192.168.7.0/24'] });
      const text = 'Not in the Allowed IPs of the tunnel, so only blocked';
      await expect(page.getByTestId('blocked-ranges')).toHaveText(`${text}: 192.168.7.0/24`);

      await button('Edit').click();
      await expect(field('Routed range')).toHaveCount(2);
      await expect(page.getByText(`${text}: 192.168.7.0/24`)).toHaveCount(1);
      await field('Routed range').nth(1).fill('10.8.7.0/24');
      await expect(page.getByText(text)).toHaveCount(0);
    });

    test('Should show in green that it is paused', async () => {
      await openDetails();
      await setStatus({ type: 'paused', reason: { type: 'wifi', wifiName: burrow } }, onBurrow);
      const green = 'rgb(110, 194, 68)';
      await expect(page.getByTestId('tunnel-enabled').getByTestId('row-subtitle')).toHaveCSS(
        'color',
        green,
      );
      const value = page.getByTestId('auto-switch-row').getByTestId('row-value');
      await expect(value).toHaveText('Paused on Burrow');
      await expect(value).toHaveCSS('color', green);
    });

    test('Should switch the tunnel and its route', async () => {
      await openDetails({ enabled: false });
      await page.getByTestId('tunnel-enabled').click();
      await expect(page.getByTestId('tunnel-enabled')).toBeChecked();
      await page.getByTestId('route-through-mullvad').click();
      await expect(page.getByTestId('route-through-mullvad')).toBeChecked();

      const { settings } = await readState();
      expect((settings.localNetworkAccess as LocalNetworkAccess).tunnels).toMatchObject([
        { enabled: true, routeThroughMullvad: true },
      ]);
    });

    test('Should not turn on a tunnel that has lost its keys', async () => {
      await openDetails({ enabled: false });
      const expected = await positions();
      await setStatus({ type: 'keys-unavailable' });
      const enable = page.getByTestId('tunnel-enabled');
      await expect(enable).toContainText('Import the configuration again.');
      await expect(enable).toBeDisabled();
      await expect(page.getByTestId('route-through-mullvad')).toBeEnabled();
      expect(await positions()).toEqual(expected);
      await page.keyboard.press('Escape');
      await expect(page.getByTestId('wireguard-switch')).toBeDisabled();
    });

    test('Should open split DNS and come back', async () => {
      await openDetails();
      await page.getByTestId('split-dns-row').click();
      await expect(heading('Split DNS')).toBeVisible();
      await page.keyboard.press('Escape');
      await util.expectRoute(RoutePath.wireGuardSettings);
      await expect(page.getByTestId('tunnel-enabled')).toBeVisible();
    });

    test('Should say in the left column why a change was not saved', async () => {
      await openDetails();
      const expected = await positions();
      await util.ipc.privateNetworks.setPolicy.handle({ type: 'error', error: 'failed' });
      await page.getByTestId('tunnel-enabled').click();
      await expect(page.getByTestId('notice-text')).toHaveText(
        'Not saved. The settings from before still apply.',
      );
      await expect(page.getByTestId('tunnel-enabled')).toBeChecked();
      expect(await positions()).toEqual(expected);
    });

    test('Should delete the tunnel only after a question', async () => {
      await openDetails();
      await button('Delete').click();
      await expect(dialog()).toContainText('This removes the WireGuard tunnel configuration');
      await expect(dialog().getByRole('button', { name: 'Cancel' })).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(dialog()).toHaveCount(0);
      await expect(page.getByTestId('tunnel-enabled')).toBeVisible();

      await button('Delete').click();
      await dialog().getByRole('button', { name: 'Delete' }).click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();
      await expect(dialog()).toHaveCount(0);
    });

    test('Should delete the tunnel that was changed while asking', async () => {
      await openDetails();
      await button('Delete').click();
      await savePolicy({ tunnels: [{ ...tunnel, enabled: false, routedPrefixes: [] }] });
      // The first answer is about settings that the page has not seen yet.
      await dialog().getByRole('button', { name: 'Delete' }).click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();
    });

    test('Should ask again when the tunnel was imported again while asking', async () => {
      await openDetails();
      await button('Delete').click();
      await savePolicy({
        tunnels: [{ ...tunnel, importId: 'second-import', endpointHost: 'other.example.net' }],
      });
      const remove = dialog().getByRole('button', { name: 'Delete' });
      await remove.click();
      await expect(dialog().getByRole('alert')).toContainText(
        'The WireGuard tunnel or local settings changed.',
      );
      // This only asks the question about the tunnel that is there now.
      await remove.click();
      await expect(dialog().getByRole('alert')).toHaveCount(0);
      await expect(dialog()).toContainText('This removes the WireGuard tunnel configuration');
      const { settings } = await readState();
      expect((settings.localNetworkAccess as LocalNetworkAccess).tunnels).toHaveLength(1);
      await remove.click();
      await expect(heading('Add WireGuard tunnel')).toBeVisible();
    });

    test('Should say why the tunnel can not be deleted', async () => {
      await openDetails();
      await util.ipc.privateNetworks.deleteTunnel.handle({
        type: 'error',
        error: 'in-use-by-split-dns',
      });
      await button('Delete').click();
      await dialog().getByRole('button', { name: 'Delete' }).click();
      await expect(dialog().getByRole('alert')).toContainText(
        'Split DNS uses the WireGuard tunnel.',
      );
      await dialog().getByRole('button', { name: 'Cancel' }).click();
      await expect(page.getByTestId('tunnel-enabled')).toBeVisible();
    });
  });

  test.describe('Routed ranges', () => {
    const openRanges = async () => {
      await openDetails();
      await button('Edit').click();
      await util.expectRoute(RoutePath.wireGuardRanges);
    };

    test('Should save changed ranges', async () => {
      await openRanges();
      await expect(button('Save ranges')).toBeDisabled();
      await button('Add range').click();
      await page.keyboard.type('10.9.0.0/24');
      await button('Save ranges').click();
      await util.expectRoute(RoutePath.wireGuardSettings);
      await expect(page.getByTestId('routed-ranges')).toHaveText('192.168.0.0/16, 10.9.0.0/24');
    });

    test('Should ask before changes are lost', async () => {
      await openRanges();
      await button('Add range').click();
      await page.keyboard.type('10.9.0.0/24');

      const ways: Array<[string, () => Promise<void>]> = [
        ['Back', () => page.getByTestId('back-button').click()],
        ['Escape', () => page.keyboard.press('Escape')],
        ['Cancel', () => button('Cancel').click()],
        ['gear', () => page.getByTestId('settings-button').click()],
        ['account', () => page.getByTestId('account-button').click()],
      ];
      for (const [name, leave] of ways) {
        await leave();
        await expect(dialog(), name).toContainText('Discard changes?');
        await page.keyboard.press('Escape');
        await expect(dialog(), name).toHaveCount(0);
        await util.expectRoute(RoutePath.wireGuardRanges);
        await expect(field('Routed range').nth(1), name).toHaveValue('10.9.0.0/24');
      }

      await page.getByTestId('settings-button').click();
      await dialog().getByRole('button', { name: 'Discard' }).click();
      await util.expectRoute(RoutePath.settings);
      const { settings } = await readState();
      expect((settings.localNetworkAccess as LocalNetworkAccess).tunnels).toMatchObject([
        { routedPrefixes: ['192.168.0.0/16'] },
      ]);
    });

    test('Should save when something else of the tunnel has changed meanwhile', async () => {
      await openRanges();
      await field('Routed range').fill('10.9.0.0/24');
      await savePolicy({ tunnels: [{ ...tunnel, routeThroughMullvad: true }] });
      await button('Save ranges').click();
      await util.expectRoute(RoutePath.wireGuardSettings);
      await expect(page.getByTestId('routed-ranges')).toHaveText('10.9.0.0/24');
      await expect(page.getByTestId('route-through-mullvad')).toBeChecked();
    });

    test('Should ask before replacing ranges that have changed meanwhile', async () => {
      await openRanges();
      await field('Routed range').fill('10.9.0.0/24');
      await savePolicy({ tunnels: [{ ...tunnel, routedPrefixes: ['10.7.0.0/24'] }] });
      await button('Save ranges').click();
      await expect(page.getByRole('alert')).toHaveText(
        'This was also changed somewhere else. Your changes are still here. Save replaces the other change.',
      );
      await expect(field('Routed range')).toHaveValue('10.9.0.0/24');
      await button('Save ranges').click();
      await util.expectRoute(RoutePath.wireGuardSettings);
      await expect(page.getByTestId('routed-ranges')).toHaveText('10.9.0.0/24');
    });

    test('Should name what is wrong with a range', async () => {
      await openRanges();
      await field('Routed range').fill('0.0.0.0/0');
      await expect(
        page.getByText('Default routes can’t be selected. Choose specific'),
      ).toBeVisible();
      await expect(button('Add range')).toBeDisabled();
      await button('Remove range 1').click();
      await expect(field('Routed range')).toBeFocused();
      await expect(field('Routed range')).toHaveValue('');
    });
  });

  test.describe('Auto-switch', () => {
    const openAutoSwitch = async (change: Partial<WireGuardTunnel> = {}) => {
      await openDetails(change);
      await page.getByTestId('auto-switch-row').click();
      await util.expectRoute(RoutePath.wireGuardAutoSwitch);
    };
    const live = () => page.getByTestId('live-match');

    test('Should save changed conditions', async () => {
      await openAutoSwitch({
        conditions: { enabled: false, mode: 'pause-on-match', wifiNames: [], cidrs: [] },
      });
      await setStatus({ type: 'connected', lastHandshake: Date.now() }, onBurrow);
      await expect(field('Wi-Fi name')).toBeDisabled();
      await expect(page.getByRole('radio').first()).toBeDisabled();

      await page.getByTestId('conditions-enabled').click();
      await expect(page.getByRole('alert')).toHaveText('Add a Wi-Fi name or IP range.');
      await field('Wi-Fi name').fill('Shed');
      await expect(page.getByRole('alert')).toHaveText(
        'Add or clear the pending entry before saving.',
      );
      await expect(button('Save')).toBeDisabled();
      await page.keyboard.press('Enter');
      await expect(button('Remove Shed')).toBeVisible();
      await button('Add current Wi-Fi (Burrow)').click();
      await button('Add current subnet (192.168.1.0/24)').click();
      await expect(live()).toContainText('Currently on Burrow (192.168.1.23/24)');
      await expect(live()).toContainText('After saving: WireGuard will pause');
      await page.getByRole('radio', { name: /Connect only on matching networks/ }).check();
      await expect(live()).toContainText('After saving: WireGuard will connect');
      await page.getByTestId('conditions-enabled').click();
      await expect(live()).not.toContainText('After saving');
      await page.getByTestId('conditions-enabled').click();
      await button('Remove Shed').click();
      await button('Save').click();

      await util.expectRoute(RoutePath.wireGuardSettings);
      await expect(page.getByTestId('auto-switch-row')).toContainText('2 conditions');
      const { settings } = await readState();
      expect((settings.localNetworkAccess as LocalNetworkAccess).tunnels[0].conditions).toEqual({
        enabled: true,
        mode: 'connect-only-on-match',
        wifiNames: [burrow],
        cidrs: ['192.168.1.0/24'],
      });
    });

    test('Should ask before replacing conditions that have changed meanwhile', async () => {
      await openAutoSwitch();
      await button('Remove Burrow').click();
      await savePolicy({
        tunnels: [{ ...tunnel, conditions: { ...tunnel.conditions, enabled: false } }],
      });
      await button('Save').click();
      await expect(page.getByRole('alert')).toHaveText(
        'This was also changed somewhere else. Your changes are still here. Save replaces the other change.',
      );
      await expect(button('Remove Burrow')).toHaveCount(0);
      await button('Save').click();
      await util.expectRoute(RoutePath.wireGuardSettings);
      const { settings } = await readState();
      expect((settings.localNetworkAccess as LocalNetworkAccess).tunnels[0].conditions).toEqual({
        ...tunnel.conditions,
        wifiNames: [],
      });
    });

    for (const size of [defaultWindowSize, minWindowSize]) {
      test(`Should move nothing when the network changes at ${size.width} wide`, async () => {
        await helpers.setWindowSize(size);
        await openAutoSwitch();
        // With all three lines in the box.
        await page.getByRole('radio', { name: /Connect only on matching networks/ }).check();
        const rows = () =>
          measureControls().then((controls) => controls.map(({ x, y, height }) => [x, y, height]));
        const expected = await rows();
        const longName = wifiNameFromText('WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW')!;
        const networks: Array<[WireGuardState, CurrentNetwork | undefined]> = [
          [{ type: 'connected', lastHandshake: Date.now() }, onCable],
          [{ type: 'paused', reason: { type: 'wifi', wifiName: burrow } }, onBurrow],
          [{ type: 'waiting-for-network' }, undefined],
          [{ type: 'keys-unavailable' }, { ...onBurrow, wifiName: undefined }],
          [{ type: 'connecting' }, { ...onBurrow, wifiName: longName }],
        ];
        for (const [state, network] of networks) {
          await setStatus(state, network);
          await expect(live()).toContainText(
            network ? `(${network.addresses[0]})` : 'Waiting for network',
          );
          expect(await rows(), state.type).toEqual(expected);
        }
        await expectNoSidewaysScrolling();
        await expectNoBlackText();
      });
    }

    test('Should let typed text be cleared while it is off', async () => {
      await openAutoSwitch();
      await field('Wi-Fi name').fill('Shed');
      await page.getByTestId('conditions-enabled').click();
      await expect(button('Save')).toBeDisabled();
      await field('Wi-Fi name').fill('');
      await expect(field('Wi-Fi name')).toBeDisabled();
      await button('Save').click();
      await util.expectRoute(RoutePath.wireGuardSettings);
      await expect(page.getByTestId('auto-switch-row')).toContainText('Off');
    });

    test('Should offer the subnet of a cable', async () => {
      await openAutoSwitch({ conditions: { ...tunnel.conditions, cidrs: ['10.20.0.0/24'] } });
      await setStatus({ type: 'connected', lastHandshake: Date.now() }, onCable);
      await expect(live()).toContainText('Currently on Ethernet (192.168.1.40/24)');
      await expect(live()).toContainText('No match / WireGuard active');
      await expect(button('Add current Wi-Fi')).toBeDisabled();
      await button('Add current subnet (192.168.1.0/24)').click();
      await expect(button('Remove 192.168.1.0/24')).toBeVisible();
      await expect(button('Add current subnet (192.168.1.0/24)')).toBeDisabled();
    });
  });

  test('Should do everything without a mouse', async () => {
    const press = async (key: string, target: Locator) => {
      for (let presses = 0; presses < 40; presses++) {
        if (await target.evaluate((element) => element === document.activeElement)) {
          return;
        }
        await page.keyboard.press(key);
      }
      await expect(target).toBeFocused();
    };

    await press('Tab', page.getByTestId('wireguard-row'));
    await page.keyboard.press('Enter');
    await press('Tab', button('Paste configuration or link'));
    await page.keyboard.press('Enter');
    await expect(field('Configuration or Amnezia link')).toBeFocused();
    await page.keyboard.insertText(configuration);
    await press('Tab', button('Review configuration'));
    await page.keyboard.press('Enter');
    await expect(heading('Import WireGuard')).toBeVisible();
    await press('Tab', button('Save'));
    await page.keyboard.press('Enter');
    await press('Tab', page.getByTestId('auto-switch-row'));
    await page.keyboard.press('Enter');
    await util.expectRoute(RoutePath.wireGuardAutoSwitch);
    await press('Tab', page.getByTestId('conditions-enabled'));
    await page.keyboard.press('Space');
    await press('Tab', page.getByRole('radio').first());
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('radio').nth(1)).toBeChecked();
    await press('Tab', field('IP range'));
    await page.keyboard.type('10.20.0.0/24');
    await page.keyboard.press('Enter');
    await press('Tab', button('Save'));
    await page.keyboard.press('Enter');
    await util.expectRoute(RoutePath.wireGuardSettings);
    await press('Tab', page.getByTestId('tunnel-enabled'));
    await page.keyboard.press('Space');
    await expect(page.getByTestId('tunnel-enabled')).toBeChecked();
  });
});
