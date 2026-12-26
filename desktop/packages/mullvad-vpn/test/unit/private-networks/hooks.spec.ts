import '../react-environment';

import { act, createElement } from 'react';
import { createRoot, Root } from 'react-dom/client';
import { Provider, ProviderProps } from 'react-redux';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type AppRenderer from '../../../src/renderer/app';
import { AppContext } from '../../../src/renderer/context';
import {
  useConditionsEditor,
  useLocalRules,
  useRangesEditor,
  useRuleEditor,
  useSplitDns,
  useSplitDnsEditor,
  useWireGuardImport,
  useWireGuardTunnel,
} from '../../../src/renderer/features/private-networks/hooks';
import { withConditions } from '../../../src/renderer/features/private-networks/utils/conditions';
import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import { useDnsCheck, usePing } from '../../../src/renderer/features/tools/hooks';
import privateNetworksActions from '../../../src/renderer/redux/private-networks/actions';
import configureStore from '../../../src/renderer/redux/store';
import {
  LocalNetworkAccess,
  PolicyChangeResult,
  PrivateNetworkState,
} from '../../../src/shared/private-networks/types';
import { createContainer } from '../react-environment';
import {
  binaryName,
  burrow,
  importPreview,
  localNetworkAccess,
  localRule,
  toolRoute,
  wireGuardTunnel,
} from './fixtures';

const success = { type: 'success' as const, value: undefined };
const support = {
  importTunnel: 'supported',
  deleteTunnel: 'supported',
  ping: 'supported',
  dnsCheck: 'supported',
} as const;

describe('Hooks', () => {
  let root: Root;
  let store: ReturnType<typeof configureStore>;

  const app = {
    showOpenDialog: vi.fn(),
    privateNetworks: {
      setPolicy: vi.fn<(policy: LocalNetworkAccess) => Promise<PolicyChangeResult>>(),
      deleteTunnel: vi.fn(),
      previewImport: vi.fn(),
      confirmImport: vi.fn(),
      cancelImport: vi.fn(() => Promise.resolve()),
    },
    tools: { inspectPingRoute: vi.fn(), runDnsCheck: vi.fn(), ping: vi.fn() },
  };

  beforeEach(() => {
    root = createRoot(createContainer());
    store = configureStore();
    vi.clearAllMocks();
    app.privateNetworks.setPolicy.mockResolvedValue(success);
  });
  afterEach(() => act(() => root.unmount()));

  const setPolicy = (policy?: LocalNetworkAccess | 'unreadable') =>
    act(() => void store.dispatch(privateNetworksActions.updateLocalNetworkAccess(policy)));
  const setState = (state: Partial<PrivateNetworkState>) =>
    act(
      () =>
        void store.dispatch(
          privateNetworksActions.updatePrivateNetworkState({ support, ...state }),
        ),
    );

  /** Runs a hook in the real store and app context. `result.current` is its latest value. */
  function render<T>(useHook: () => T): { current: T } {
    const result = {} as { current: T };
    const Component = () => {
      const value = useHook();
      result.current = value;
      return null;
    };
    const context = { app: app as unknown as AppRenderer };
    act(() =>
      root.render(
        createElement(
          AppContext.Provider,
          { value: context },
          createElement(Provider, { store } as ProviderProps, createElement(Component)),
        ),
      ),
    );
    return result;
  }

  const saved = () => app.privateNetworks.setPolicy.mock.lastCall![0];
  const tunnel = wireGuardTunnel();
  const rule = localRule();

  it('should follow the tunnel and save its switch against what was shown', async () => {
    const result = render(useWireGuardTunnel);
    expect(result.current).toMatchObject({ condition: 'loading', canChange: false });

    setPolicy(localNetworkAccess());
    expect(result.current).toMatchObject({ condition: 'ready', tunnel: undefined });

    const policy = localNetworkAccess({ tunnels: [tunnel] });
    setPolicy(policy);
    setState({
      wireGuardStatus: {
        revision: 1,
        state: { type: 'paused', reason: { type: 'wifi', wifiName: burrow } },
      },
    });
    expect(result.current).toMatchObject({ statusText: 'Paused on Burrow', canChange: true });

    await act(() => result.current.setEnabled(false));
    expect(saved()).toEqual({ ...policy, tunnels: [{ ...tunnel, enabled: false }] });
  });

  it('should report a conflict once and not save again by itself', async () => {
    const result = render(useWireGuardTunnel);
    setPolicy(localNetworkAccess({ tunnels: [tunnel] }));
    app.privateNetworks.setPolicy.mockResolvedValue({ type: 'error', error: 'conflict' });
    let resolved: boolean | undefined;
    await act(async () => {
      resolved = await result.current.setEnabled(false);
    });
    expect(resolved).toBe(false);
    expect(result.current.errorText).toBe('This list changed. Review and save again.');
    setPolicy(localNetworkAccess({ snapshot: 'second', tunnels: [tunnel] }));
    expect(app.privateNetworks.setPolicy).toHaveBeenCalledTimes(1);
  });

  it('should delete the tunnel that was shown', async () => {
    const result = render(useWireGuardTunnel);
    setPolicy(localNetworkAccess({ tunnels: [tunnel] }));
    app.privateNetworks.deleteTunnel.mockResolvedValue({
      type: 'error',
      error: 'in-use-by-split-dns',
    });
    await act(() => result.current.deleteTunnel());
    expect(app.privateNetworks.deleteTunnel).toHaveBeenCalledWith('first');
    expect(result.current.errorText).toMatch(/^Split DNS uses the WireGuard tunnel/);
  });

  it('should import a file, and release it when the page closes', async () => {
    const result = render(useWireGuardImport);
    setPolicy(localNetworkAccess());
    app.showOpenDialog.mockResolvedValue({ filePaths: [] });
    await act(() => result.current.previewFile());
    expect(app.privateNetworks.previewImport).not.toHaveBeenCalled();

    app.showOpenDialog.mockResolvedValue({ filePaths: ['/home/user/tunnel.conf'] });
    const preview = importPreview({ routedPrefixes: [] });
    app.privateNetworks.previewImport.mockResolvedValue({ type: 'success', value: preview });
    await act(() => result.current.previewFile());
    expect(app.privateNetworks.previewImport).toHaveBeenCalledWith({
      type: 'file',
      path: '/home/user/tunnel.conf',
    });
    expect(result.current).toMatchObject({
      preview,
      suggestedRange: '10.8.0.0/24',
      defaultRoutes: ['0.0.0.0/0'],
      canSave: true,
    });
    act(() => root.render(null));
    await vi.waitFor(() => expect(app.privateNetworks.cancelImport).toHaveBeenCalled());
    expect(app.privateNetworks.cancelImport).toHaveBeenCalledWith('draft-1');
  });

  it('should keep pasted keys out of the store', async () => {
    const result = render(useWireGuardImport);
    setPolicy(localNetworkAccess());
    app.privateNetworks.previewImport.mockResolvedValue({ type: 'error', error: 'invalid-input' });
    await act(() => result.current.previewText('PrivateKey = canary'));
    expect(result.current.errorText).toBe('Check your WireGuard configuration and try again.');
    expect(JSON.stringify([store.getState(), result.current])).not.toContain('canary');
  });

  it('should edit the ranges and conditions of the tunnel', async () => {
    const policy = localNetworkAccess({ tunnels: [tunnel] });
    setPolicy(policy);
    const ranges = render(() => useRangesEditor(tunnel));
    expect(ranges.current.dirty).toBe(false);
    act(() => ranges.current.setRanges([createRow('0.0.0.0/0')]));
    await act(() => ranges.current.save());
    expect(ranges.current.errorText).toMatch(/^Default routes/);
    act(() => ranges.current.setRanges([createRow('10.9.0.0/16')]));
    expect(ranges.current).toMatchObject({ dirty: true, errorText: undefined });
    await act(() => ranges.current.save());
    expect(saved().tunnels[0].routedPrefixes).toEqual(['10.9.0.0/16']);

    setState({
      wireGuardStatus: {
        revision: 1,
        state: { type: 'connected', lastHandshake: 1 },
        network: { transport: 'ethernet', addresses: ['192.168.1.40/24'] },
      },
    });
    const conditions = render(() => useConditionsEditor(policy));
    act(() => conditions.current.update((draft) => withConditions(draft, { enabled: true })));
    expect(conditions.current).toMatchObject({
      canSave: false,
      errorText: 'Add a Wi-Fi name or IP range.',
      currentSubnet: '192.168.1.0/24',
    });
    act(() => conditions.current.addCurrentSubnet());
    expect(conditions.current).toMatchObject({
      canSave: true,
      liveText: 'WireGuard active',
      futureText: 'After saving: WireGuard will pause',
    });
    await act(() => conditions.current.save());
    expect(saved().tunnels[0].conditions).toEqual({
      enabled: true,
      mode: 'pause-on-match',
      wifiNames: [],
      cidrs: ['192.168.1.0/24'],
    });
  });

  it('should say that conditions are not available', async () => {
    const policy = localNetworkAccess({ tunnels: [tunnel] });
    setPolicy(policy);
    setState({
      localNetworkStatus: {
        revision: 1,
        observerAvailable: false,
        forwarding: 'not-available',
        connectedWifi: { type: 'unknown', reason: 'pending' },
        rules: [],
      },
    });
    const text = 'This is not available in this version yet.';
    const editor = render(() => useConditionsEditor(policy));
    expect(editor.current).toMatchObject({ networkText: text, errorText: undefined });

    act(() =>
      editor.current.update((draft) =>
        withConditions(draft, { enabled: true, cidrs: ['192.168.1.0/24'] }),
      ),
    );
    // Nobody knows what saving would do on this network.
    expect(editor.current).toMatchObject({ canSave: true, futureText: undefined });
    app.privateNetworks.setPolicy.mockResolvedValue({ type: 'error', error: 'unsupported' });
    await act(() => editor.current.save());
    expect(editor.current.errorText).toBe(text);
  });

  it('should list, change and delete local rules', async () => {
    const policy = localNetworkAccess({ rules: [rule] });
    setPolicy(policy);
    setState({
      localNetworkStatus: {
        revision: 1,
        observerAvailable: true,
        forwarding: 'active',
        connectedWifi: { type: 'known', wifiName: burrow },
        rules: [{ id: rule.id, state: { type: 'forwarding' } }],
      },
    });
    const result = render(useLocalRules);
    expect(result.current.rules).toEqual([
      {
        rule,
        name: 'Home',
        rangesText: '192.168.1.0/24',
        networkText: 'Wi-Fi: Burrow',
        stateText: 'Forwarding',
      },
    ]);
    await act(() => result.current.setEnabled(true));
    expect(saved().enabled).toBe(true);
    await act(() => result.current.deleteRule(rule));
    expect(saved().rules).toEqual([]);
    app.privateNetworks.setPolicy.mockClear();
    await act(() => result.current.deleteRule({ ...rule, name: 'Before' }));
    expect(app.privateNetworks.setPolicy).not.toHaveBeenCalled();
    expect(result.current.errorText).toBe('This list changed. Review and save again.');
  });

  it('should fill the connected Wi-Fi into a rule as soon as it is known', async () => {
    setPolicy(localNetworkAccess());
    const result = render(() => useRuleEditor());
    act(() => result.current.update((draft) => ({ ...draft, ranges: [createRow('10.0.0.1/8')] })));
    await act(() => result.current.save());
    expect(result.current.suggestedRange).toBe('10.0.0.0/8');
    act(() => result.current.update((draft) => ({ ...draft, ranges: [createRow('10.0.0.0/8')] })));
    act(() => result.current.fillConnectedWifi());
    expect(result.current.wifiText).toBe('Waiting for the Wi-Fi name');
    setState({
      localNetworkStatus: {
        revision: 1,
        observerAvailable: true,
        forwarding: 'off',
        connectedWifi: { type: 'known', wifiName: binaryName },
        rules: [],
      },
    });
    expect(result.current.wifiText).toBeUndefined();
    await act(() => result.current.save());
    expect(saved().rules[0]).toMatchObject({ cidrs: ['10.0.0.0/8'], wifiNames: [binaryName] });
  });

  it('should set up split DNS and show it', async () => {
    const page = render(useSplitDns);
    setPolicy(localNetworkAccess());
    expect(page.current.needsConnection).toBe(true);
    const policy = localNetworkAccess({ rules: [rule] });
    setPolicy(policy);
    expect(page.current).toMatchObject({ needsConnection: false, needsSetup: true });
    let answer: string | undefined;
    await act(async () => {
      answer = await page.current.setEnabled(true);
    });
    expect(answer).toBe('needs-editor');

    const editor = render(() => useSplitDnsEditor(policy));
    expect(editor.current).toMatchObject({ turnsOn: true, paths: ['local'], canSave: false });
    act(() =>
      editor.current.update((draft) => ({
        ...draft,
        domains: [createRow('home.arpa')],
        resolver: '192.168.1.1',
      })),
    );
    expect(editor.current.canSave).toBe(true);
    await act(() => editor.current.save());
    setPolicy(saved());
    const configured = render(useSplitDns);
    expect(configured.current).toMatchObject({
      enabled: true,
      domains: ['home.arpa'],
      pathText: 'Local network directly',
      ruleText: 'Home - Wi-Fi: Burrow',
      usedOnText: 'Used on Wi-Fi: Burrow',
      rowText: 'On',
    });
  });

  it('should send the user to the editor for split DNS settings that it can repair', () => {
    const splitDns = { enabled: true, suffixes: ['home.'] };
    setPolicy(localNetworkAccess({ rules: [rule], splitDns }));
    const page = render(useSplitDns);
    expect(page.current).toMatchObject({ needsRepair: true, canChange: false });
    expect(page.current.conditionText).toMatch(/Edit them to fix this/);
    expect(render(useLocalRules).current.conditionText).toMatch(/Editing is unavailable/);
  });

  it('should not offer to change settings that it can not read', async () => {
    const result = render(useLocalRules);
    setPolicy('unreadable');
    expect(result.current).toMatchObject({ canChange: false, rules: [] });
    expect(result.current.conditionText).toMatch(/could not be read/);
    await act(() => result.current.setEnabled(true));
    expect(app.privateNetworks.setPolicy).not.toHaveBeenCalled();
  });

  it('should run the tools and show unsupported ones as normal', async () => {
    const route = toolRoute({ kind: 'blocked', blockReason: 'wireguard-off' });
    app.tools.inspectPingRoute.mockResolvedValue({ type: 'success', value: route });
    const ping = render(usePing);
    act(() => ping.current.edit('192.168.1.20'));
    await act(() => ping.current.start());
    expect(ping.current).toMatchObject({
      destination: '192.168.1.20',
      countsText: '0 sent',
      route: {
        title: 'Blocked',
        details: [{ text: 'Nothing sent. WireGuard is off.', error: true }],
      },
    });
    expect(app.tools.ping).not.toHaveBeenCalled();

    app.tools.runDnsCheck.mockResolvedValue({ type: 'error', error: 'unsupported' });
    const dnsCheck = render(useDnsCheck);
    act(() => dnsCheck.current.edit('nas.home.arpa'));
    await act(() => dnsCheck.current.start());
    expect(dnsCheck.current.errorText).toBe('This is not available in this version yet.');
  });
});
