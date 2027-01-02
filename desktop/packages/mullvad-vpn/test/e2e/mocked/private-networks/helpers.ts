import { expect, Locator } from '@playwright/test';
import { ElectronApplication, Page } from 'playwright';

import type { IpcRendererEventChannel } from '../../../../src/renderer/lib/ipc-event-channel';
import {
  LocalNetworkAccess,
  LocalNetworkStatus,
  LocalRule,
  NewestPolicy,
  PrivateNetworkState,
  WireGuardTunnel,
} from '../../../../src/shared/private-networks/types';
import { RoutePath } from '../../../../src/shared/routes';
import { Size } from '../../../../src/shared/window-size';
import { MockedTestUtils } from '../mocked-utils';

type RendererWindow = { ipc: typeof IpcRendererEventChannel };

const hex = (text: string) => Buffer.from(text).toString('hex');

export const homeRule: LocalRule = {
  id: '00000000-0000-0000-0000-000000000001',
  name: 'Home',
  enabled: true,
  cidrs: ['192.168.1.0/24'],
  wifiNames: [hex('Burrow')],
};
export const workshopRule: LocalRule = {
  id: '00000000-0000-0000-0000-000000000002',
  name: 'Workshop',
  enabled: true,
  cidrs: ['10.20.0.0/24'],
  wifiNames: [hex('Shed')],
};
export const labRule: LocalRule = {
  id: '00000000-0000-0000-0000-000000000003',
  name: 'Lab',
  enabled: true,
  cidrs: ['172.16.5.0/24'],
  wifiNames: [],
};
export const tunnel: WireGuardTunnel = {
  id: 'b0b28095-1f34-48e9-b432-7844a81d7ca5',
  importId: 'first-import',
  enabled: true,
  routeThroughMullvad: false,
  routedPrefixes: ['192.168.0.0/16'],
  conditions: { enabled: false, mode: 'pause-on-match', wifiNames: [], cidrs: [] },
  peerAllowedIps: ['0.0.0.0/0'],
  addresses: ['10.8.0.2/32'],
  endpointHost: 'vpn.example.net',
  endpointPort: 51820,
  dnsServers: [],
  amneziaWg: false,
};

export const createHelpers = (app: ElectronApplication, page: Page, util: MockedTestUtils) => {
  const readPolicy = () =>
    page.evaluate(
      () =>
        (window as unknown as RendererWindow).ipc.state.get().settings
          .localNetworkAccess as LocalNetworkAccess,
    );
  const readState = () =>
    page.evaluate(
      () => (window as unknown as RendererWindow).ipc.state.get().privateNetworks,
    ) as Promise<PrivateNetworkState>;

  /** Changes the settings from outside of the page, like the command line does. */
  const changePolicy = async (change: Partial<LocalNetworkAccess>) => {
    const policy = { ...(await readPolicy()), ...change };
    const result = await page.evaluate(
      (policy) => (window as unknown as RendererWindow).ipc.privateNetworks.setPolicy(policy),
      policy,
    );
    expect(result.type).toBe('success');
  };

  const changeStatus = async (change: Partial<LocalNetworkStatus>) => {
    const state = await readState();
    await util.ipc.privateNetworks[''].notify({
      ...state,
      localNetworkStatus: { ...state.localNetworkStatus!, ...change },
    });
  };

  /** Opens a page by its path, for pages that don't have a row in the settings to click on. */
  const open = async (path: string) => {
    await util.ipc.app.openRoute.notify(path as RoutePath);
    await util.expectRoute(path);
  };

  /**
   * The same between clicking and saving: the next save finds newer settings that the page hasn't
   * been told about.
   */
  const changePolicyDuringSave = (change: Partial<LocalNetworkAccess>) =>
    app.evaluate(
      ({ ipcMain }, { saveEvent, readEvent, change }) => {
        type Handler = (event: unknown, argument?: unknown) => Promise<unknown>;
        // Electron has no public way to get at a handler.
        const internals = ipcMain as unknown as Record<string, Map<string, Handler>>;
        const handlers = internals['_invokeHandlers'];
        const save = handlers.get(saveEvent)!;
        handlers.set(saveEvent, async (event, policy) => {
          handlers.set(saveEvent, save);
          const { value } = (await handlers.get(readEvent)!(event)) as {
            value: { policy: object };
          };
          await save(event, { ...value.policy, ...change });
          return save(event, policy);
        });
      },
      {
        saveEvent: util.ipc.privateNetworks.setPolicy.eventKey,
        readEvent: util.ipc.privateNetworks.readPolicy.eventKey,
        change,
      },
    );

  /** The daemon gets the change and does not answer before `finishSaving`. */
  const holdSaving = () => holdCall(util.ipc.privateNetworks.setPolicy.eventKey);
  const holdCall = (event: string) =>
    app.evaluate(({ ipcMain }, event) => {
      ipcMain.removeHandler(event);
      ipcMain.handle(
        event,
        () =>
          new Promise((resolve) => {
            const finish = (value: unknown = { type: 'success' }) =>
              resolve({ type: 'success', value });
            Object.assign(globalThis, { finishSaving: finish });
          }),
      );
    }, event);

  /** The daemon goes away with the next save, and the app waits for it until `endAbsence`. */
  const loseDaemonDuringSave = async () => {
    await util.ipc.privateNetworks.setPolicy.handle({ type: 'error', error: 'failed' });
    await holdCall(util.ipc.privateNetworks.readPolicy.eventKey);
  };
  const endAbsence = (newest: NewestPolicy) =>
    app.evaluate(
      (_electron, newest) =>
        (globalThis as unknown as { finishSaving: (value: unknown) => void }).finishSaving(newest),
      newest,
    );
  /** The daemon tells its settings, without a change by the app. */
  const showSettings = async (localNetworkAccess: LocalNetworkAccess) => {
    const settings = await page.evaluate(
      () => (window as unknown as RendererWindow).ipc.state.get().settings,
    );
    await util.ipc.settings[''].notify({ ...settings, localNetworkAccess });
  };
  const finishSaving = () =>
    app.evaluate(() => (globalThis as unknown as { finishSaving: () => void }).finishSaving());

  const setWindowSize = async (size: Size) => {
    await app.evaluate(({ BrowserWindow }, { width, height }) => {
      BrowserWindow.getAllWindows()[0].setContentSize(width, height);
    }, size);
    await page.waitForFunction(
      ({ width, height }) => window.innerWidth === width && window.innerHeight === height,
      size,
    );
  };

  /** What doesn't fit in the page from side to side. */
  const findCutOff = () =>
    page.evaluate(() => {
      const column = document.querySelector('[data-testid="page-column"]')!;
      const right = column.getBoundingClientRect().right;
      return Array.from(column.querySelectorAll('main, main *, footer, footer *'))
        .filter((element) => element.getBoundingClientRect().right > right + 0.5)
        .map((element) => element.outerHTML.slice(0, 120));
    });

  return {
    readPolicy,
    changePolicy,
    changePolicyDuringSave,
    changeStatus,
    open,
    holdSaving,
    finishSaving,
    loseDaemonDuringSave,
    endAbsence,
    showSettings,
    setWindowSize,
    findCutOff,
  };
};

export type PrivateNetworksHelpers = ReturnType<typeof createHelpers>;

/** Where these controls are, to compare before and after something changes. */
export async function positions(controls: Locator): Promise<number[][]> {
  // The browser keeps the page in place while something above grows, but only in the next frame.
  // A dialog also grows a little while it opens.
  await controls.page().evaluate(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const transitions = document
      .getAnimations()
      .filter((animation) => animation instanceof CSSTransition);
    await Promise.allSettled(transitions.map(({ finished }) => finished));
  });
  return controls.evaluateAll((elements) =>
    elements.map((element) => {
      const { x, y, width, height } = element.getBoundingClientRect();
      return [x, y, width, height].map((value) => Math.round(value * 2) / 2);
    }),
  );
}
