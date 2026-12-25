import { expect, test } from '@playwright/test';
import { Page } from 'playwright';

import type { IpcRendererEventChannel } from '../../../../src/renderer/lib/ipc-event-channel';
import {
  LocalNetworkAccess,
  PrivateNetworkState,
} from '../../../../src/shared/private-networks/types';
import { RoutesObjectModel } from '../../route-object-models';
import { MockedTestUtils, startMockedApp } from '../mocked-utils';

type RendererWindow = { ipc: typeof IpcRendererEventChannel };

const CANARY = 'canarycanarycanary';

let page: Page;
let util: MockedTestUtils;

// Covers the calls between the renderer and the main process. The screens have their own tests.
test.describe('WireGuard, local network and tools', () => {
  test.beforeEach(async () => {
    ({ page, util } = await startMockedApp());
    await new RoutesObjectModel(page, util).main.waitForRoute();
  });
  test.afterEach(async () => {
    await util?.closePage();
  });

  const readState = () =>
    page.evaluate(() => {
      const { settings, privateNetworks } = (window as unknown as RendererWindow).ipc.state.get();
      return {
        policy: settings.localNetworkAccess as LocalNetworkAccess,
        state: privateNetworks as PrivateNetworkState,
      };
    });
  const setPolicy = (policy: LocalNetworkAccess) =>
    page.evaluate(
      (policy) => (window as unknown as RendererWindow).ipc.privateNetworks.setPolicy(policy),
      policy,
    );

  test('Should save a rule once and refuse an outdated change', async () => {
    const { policy } = await readState();
    const rule = {
      id: '00000000-0000-0000-0000-000000000001',
      name: 'Home',
      enabled: true,
      cidrs: ['192.168.1.0/24'],
      wifiNames: [],
    };
    const changed = { ...policy, enabled: true, rules: [rule] };
    expect(await setPolicy(changed)).toEqual({ type: 'success', value: undefined });
    expect(await setPolicy({ ...policy, enabled: false })).toEqual({
      type: 'error',
      error: 'conflict',
    });
    const { policy: stored, state } = await readState();
    expect(stored).toEqual({ ...changed, snapshot: stored.snapshot });
    expect(state.localNetworkStatus?.rules).toEqual([
      { id: rule.id, state: { type: 'forwarding' } },
    ]);
  });

  test('Should import a tunnel without keeping its keys', async () => {
    const logged: string[] = [];
    page.on('console', (message) => logged.push(message.text()));
    const preview = await page.evaluate(
      (text) =>
        (window as unknown as RendererWindow).ipc.privateNetworks.previewImport({
          type: 'text',
          text,
        }),
      `[Interface]\nPrivateKey = ${CANARY}`,
    );
    expect(preview.type).toBe('success');
    const draftId = preview.type === 'success' ? preview.value.draftId : '';
    const confirmed = await page.evaluate(
      (draftId) =>
        (window as unknown as RendererWindow).ipc.privateNetworks.confirmImport({
          draftId,
          routedPrefixes: ['10.8.0.0/24'],
        }),
      draftId,
    );
    expect(confirmed.type).toBe('success');
    const stored = await readState();
    expect(stored.policy.tunnels).toMatchObject([
      { enabled: false, routedPrefixes: ['10.8.0.0/24'] },
    ]);
    const everything = await page.evaluate(() =>
      JSON.stringify((window as unknown as RendererWindow).ipc.state.get()),
    );
    expect(everything + logged.join()).not.toContain(CANARY);
  });

  test('Should let a test answer a call itself', async () => {
    const unsupported = { type: 'error', error: 'unsupported' } as const;
    await util.ipc.tools.runDnsCheck.handle(unsupported);
    const result = await page.evaluate(() =>
      (window as unknown as RendererWindow).ipc.tools.runDnsCheck('nas.home.arpa'),
    );
    expect(result).toEqual(unsupported);
  });
});
