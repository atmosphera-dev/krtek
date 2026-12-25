import { expect, test } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import {
  DnsCheckAnswer,
  PingProbe,
  ToolRoute,
} from '../../../../src/shared/private-networks/types';
import { RoutePath } from '../../../../src/shared/routes';
import { defaultWindowSize, minWindowSize } from '../../../../src/shared/window-size';
import { RoutesObjectModel } from '../../route-object-models';
import { createHelpers, MainLayoutHelpers } from '../main-layout/helpers';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';

const wireGuardRoute: ToolRoute = {
  kind: 'wireguard',
  blockReason: 'unspecified',
  range: '192.168.0.0/16',
  interfaceName: 'wlp2s0',
  wifiName: 'Hotel guest',
  transport: 'wifi',
  captureEpoch: 0,
  networkHandle: 0,
};
const blockedRoute: ToolRoute = {
  kind: 'blocked',
  blockReason: 'wireguard-off',
  range: '192.168.0.0/16',
  captureEpoch: 0,
  networkHandle: 0,
};
const answer: DnsCheckAnswer = {
  ipv6: false,
  outcome: 'response',
  responseCode: 0,
  addresses: ['192.168.1.20'],
  latencyMs: 23,
  server: '192.168.1.1',
  route: { ...wireGuardRoute, range: undefined, suffix: 'home.arpa.' },
};

let app: ElectronApplication;
let page: Page;
let util: MockedTestUtils;
let routes: RoutesObjectModel;
let helpers: MainLayoutHelpers;

const target = () => page.getByTestId('tool-target');
const action = () => page.getByTestId('tool-action');
const route = () => page.getByTestId('tool-route');
const probes = () => page.getByTestId('ping-probe');
const totals = () => page.getByTestId('ping-totals');
const answers = () => page.getByTestId('dns-answers');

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

// Answers pings only when the test says so, to look at the page in the meantime.
const holdPings = () =>
  app.evaluate(({ ipcMain }, event) => {
    const waiting: Array<(probe: unknown) => void> = [];
    Object.assign(globalThis, { waitingPings: waiting });
    ipcMain.removeHandler(event);
    ipcMain.handle(event, () => new Promise((resolve) => waiting.push(resolve)));
  }, util.ipc.tools.ping.eventKey);
const answerPing = async (probe: PingProbe) => {
  await expect
    .poll(() =>
      app.evaluate(
        () => (globalThis as unknown as { waitingPings: unknown[] }).waitingPings.length,
      ),
    )
    .toBe(1);
  await app.evaluate((_electron, value) => {
    const { waitingPings } = globalThis as unknown as {
      waitingPings: Array<(response: unknown) => void>;
    };
    waitingPings.shift()!({ type: 'success', value });
  }, probe);
};

test.describe('Ping', () => {
  test.beforeEach(async () => {
    await page.getByTestId('settings-row-ping').click();
    await util.expectRoute(RoutePath.ping);
    await expect(route()).toContainText('No probe yet');
  });

  test('Should ping four times and show the way', async () => {
    await util.ipc.tools.inspectPingRoute.handle({ type: 'success', value: wireGuardRoute });
    await target().fill('192.168.1.20');
    await target().press('Enter');

    await expect(totals()).toHaveText('4 sent / 4 received / 0% lossavg 21.6 ms');
    await expect(probes()).toHaveCount(4);
    await expect(probes().first()).toHaveText('seq=121.6 ms');
    await expect(page.getByTestId('ping-destination')).toHaveText('192.168.1.20');
    await expect(route()).toContainText('WireGuard tunnel');
    await expect(route()).toContainText('Routed range: 192.168.0.0/16');
    await expect(route()).toContainText('Wi-Fi: Hotel guest (wlp2s0)');
    // Text without a color of its own is black, and so is nearly the panel behind it.
    const blackTexts = await page.getByTestId('ping-results').evaluate((results) =>
      Array.from(results.querySelectorAll('*'))
        .filter((element) => getComputedStyle(element).color === 'rgb(0, 0, 0)')
        .map((element) => element.textContent),
    );
    expect(blackTexts).toEqual([]);
    // The keyboard stays where it was.
    await expect(target()).toBeFocused();
  });

  test('Should send nothing when the way is blocked', async () => {
    await util.ipc.tools.inspectPingRoute.handle({ type: 'success', value: blockedRoute });
    await target().fill('192.168.1.20');
    await action().click();

    await expect(route()).toContainText('Nothing sent. WireGuard is off.');
    await expect(totals()).toHaveText('0 sent');
    await expect(probes()).toHaveCount(0);
  });

  for (const { name, size } of [
    { name: 'default', size: defaultWindowSize },
    { name: 'smallest', size: minWindowSize },
  ]) {
    test(`Should keep the button in place while it runs in the ${name} window`, async () => {
      await helpers.setWindowSize(size);
      await util.ipc.tools.inspectPingRoute.handle({ type: 'success', value: wireGuardRoute });
      const buttonBox = async () => {
        await helpers.waitForTransitions();
        return (await action().boundingBox())!;
      };
      const expected = await buttonBox();

      await target().fill('not an address!');
      await action().click();
      await expect(target()).toHaveAttribute('aria-invalid', 'true');
      await expect(page.getByLabel('Enter an IP address or hostname.')).toBeVisible();
      expect(await buttonBox()).toEqual(expected);

      await target().fill('192.168.1.20');
      await holdPings();
      await action().click();
      await expect(action()).toHaveText('Stop');
      expect(await buttonBox()).toEqual(expected);
      for (let i = 0; i < 4; i++) {
        await answerPing({ outcome: 'reply', sent: true, latencyMs: 20 + i });
        await expect(probes()).toHaveCount(i + 1);
        expect(await buttonBox()).toEqual(expected);
      }
      await expect(action()).toHaveText('Ping');
      await expect(totals()).toContainText('4 sent');

      // Starting again from the end of the results takes them away, and the page gets shorter.
      await totals().scrollIntoViewIfNeeded();
      expect(await buttonBox()).toEqual(expected);
      await action().click();
      await expect(probes()).toHaveCount(0);
      expect(await buttonBox()).toEqual(expected);
    });
  }

  test('Should keep what came in when it is stopped', async () => {
    await holdPings();
    await target().fill('192.168.1.20');
    await action().click();
    await answerPing({ outcome: 'timeout', sent: true });
    await expect(probes()).toHaveText(['seq=1Timeout']);
    await action().click();
    await expect(action()).toHaveText('Ping');
    await expect(totals()).toHaveText('1 sent / 0 received / 100% lossNo replies');
  });

  test('Should say why there was no ping', async () => {
    await util.ipc.tools.runDnsCheck.handle({
      type: 'success',
      value: [{ ...answer, responseCode: 3, addresses: [] }],
    });
    await target().fill('nowhere.home.arpa');
    await action().click();
    await expect(page.getByTestId('ping-results')).toContainText('No ping sent');
    await expect(totals()).toHaveText('Could not resolve the hostname.');
  });

  test('Should explain a daemon that can not ping', async () => {
    const { x, y } = (await action().boundingBox())!;
    await util.ipc.privateNetworks[''].notify({
      support: {
        importTunnel: 'unsupported',
        deleteTunnel: 'unsupported',
        ping: 'unsupported',
        dnsCheck: 'unsupported',
      },
    });
    await expect(route()).toContainText('This is not available in this version yet.');
    await expect(target()).toBeDisabled();
    await expect(action()).toBeDisabled();
    expect(await action().boundingBox()).toMatchObject({ x, y });

    await page.keyboard.press('Escape');
    await util.expectRoute(RoutePath.settings);
  });
});

test.describe('DNS check', () => {
  test.beforeEach(async () => {
    await page.getByTestId('settings-row-dns-check').click();
    await util.expectRoute(RoutePath.dnsCheck);
  });

  const check = async (value: DnsCheckAnswer[]) => {
    await util.ipc.tools.runDnsCheck.handle({ type: 'success', value });
    await target().fill('nas.home.arpa');
    await action().click();
  };

  test('Should show both answers, the server and the way', async () => {
    await check([answer, { ...answer, ipv6: true, addresses: [], latencyMs: 12 }]);

    await expect(route()).toContainText('WireGuard tunnel');
    await expect(route()).toContainText('Split DNS: home.arpa');
    await expect(route()).toContainText('DNS server used192.168.1.1');
    await expect(page.getByTestId('tool-route-row')).toHaveCount(1);
    await expect(page.getByTestId('dns-answer')).toHaveText([
      'A (IPv4)NOERROR192.168.1.20',
      'AAAA (IPv6)NOERRORNo records',
    ]);
    await expect(answers()).toContainText('Latency23 ms');
  });

  test('Should show each way when the questions went different ways', async () => {
    const direct: ToolRoute = { ...wireGuardRoute, kind: 'system-dns', range: undefined };
    await check([answer, { ...answer, ipv6: true, server: '9.9.9.9', route: direct }]);
    await expect(page.getByTestId('tool-route-row')).toHaveCount(2);
  });

  test('Should explain failed answers', async () => {
    await check([{ ...answer, responseCode: 3, addresses: [] }]);
    await expect(answers()).toContainText('NXDOMAINDomain not found.');
    await check([{ ...answer, responseCode: 2, addresses: [] }]);
    await expect(answers()).toContainText('SERVFAILThe server could not answer.');
    await check([{ ...answer, responseCode: 5, addresses: [] }]);
    await expect(answers()).toContainText('REFUSED');
    await check([{ ...answer, outcome: 'timeout', responseCode: undefined, addresses: [] }]);
    await expect(answers()).toContainText('TimeoutNo reply from the server.');
  });

  test('Should explain a daemon that can not check, also after a result', async () => {
    await check([answer]);
    await expect(answers()).toBeVisible();
    await util.ipc.privateNetworks[''].notify({
      support: {
        importTunnel: 'unsupported',
        deleteTunnel: 'unsupported',
        ping: 'unsupported',
        dnsCheck: 'unsupported',
      },
    });
    await expect(route()).toContainText('This is not available in this version yet.');
    await expect(action()).toBeDisabled();
  });

  test('Should say that split DNS has nowhere to ask', async () => {
    await check([
      {
        ...answer,
        outcome: 'blocked',
        responseCode: undefined,
        addresses: [],
        server: undefined,
        route: {
          ...blockedRoute,
          range: undefined,
          blockReason: 'split-dns-unavailable',
          suffix: 'home.arpa.',
        },
      },
    ]);
    await expect(route()).toContainText(
      'Split DNS matched home.arpa. Neither the local network nor WireGuard is active.',
    );
    await expect(route()).toContainText('None - no query sent');
    await expect(answers()).toContainText('No route to the split DNS server.');
    await expect(answers()).not.toContainText('Latency');
  });

  test('Should keep the button in place and refuse what is not a name', async () => {
    const expected = await action().boundingBox();
    await target().fill('.lan');
    await target().press('Enter');
    await expect(page.getByLabel('Enter a domain name.')).toBeVisible();
    expect(await action().boundingBox()).toEqual(expected);
    await check([answer]);
    await expect(answers()).toBeVisible();
    expect(await action().boundingBox()).toEqual(expected);
  });
});
