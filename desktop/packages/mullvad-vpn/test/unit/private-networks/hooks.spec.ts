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
  NewestPolicy,
  PolicyChangeResult,
  PrivateNetworkState,
} from '../../../src/shared/private-networks/types';
import { createContainer } from '../react-environment';
import {
  binaryName,
  burrow,
  deferred,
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
      readPolicy: vi.fn<() => Promise<NewestPolicy>>(),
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
  /** The next save finds these settings instead of the ones it was made for. */
  const meetChange = (policy: LocalNetworkAccess) => {
    app.privateNetworks.setPolicy.mockResolvedValueOnce({ type: 'error', error: 'conflict' });
    app.privateNetworks.readPolicy.mockResolvedValue({ policy, reconnected: false });
  };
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

  it('should switch in the newest settings when others have changed them', async () => {
    const result = render(useWireGuardTunnel);
    setPolicy(localNetworkAccess({ tunnels: [tunnel] }));
    const newer = localNetworkAccess({ snapshot: 'second', rules: [rule], tunnels: [tunnel] });
    meetChange(newer);
    let resolved: boolean | undefined;
    await act(async () => {
      resolved = await result.current.setEnabled(false);
    });
    expect(resolved).toBe(true);
    expect(result.current.errorText).toBeUndefined();
    expect(saved()).toEqual({ ...newer, tunnels: [{ ...tunnel, enabled: false }] });
  });

  it('should keep the entries of every editor after a conflict and then replace', async () => {
    const policy = localNetworkAccess({ rules: [rule], tunnels: [tunnel] });
    setPolicy(policy);
    const conditions = { ...tunnel.conditions, cidrs: ['172.16.0.0/16'] };
    const newer = localNetworkAccess({
      snapshot: 'second',
      rules: [{ ...rule, name: 'Theirs' }],
      tunnels: [{ ...tunnel, enabled: false, routedPrefixes: ['10.7.0.0/16'], conditions }],
      splitDns: { enabled: false, suffixes: ['theirs.'] },
    });
    const text =
      'This was also changed somewhere else. Your changes are still here. Save replaces the other change.';
    const saveTwice = async (
      editor: { current: { save: () => Promise<boolean>; errorText?: string } },
      isKept: () => void,
    ) => {
      app.privateNetworks.setPolicy.mockClear();
      meetChange(newer);
      let closes: boolean | undefined;
      const save = () =>
        act(async () => {
          closes = await editor.current.save();
        });
      await save();
      expect(closes).toBe(false);
      expect(editor.current.errorText).toBe(text);
      isKept();
      expect(app.privateNetworks.setPolicy).toHaveBeenCalledTimes(1);

      setPolicy(newer);
      await save();
      expect(closes).toBe(true);
      setPolicy(policy);
      return saved();
    };

    const ranges = render(() => useRangesEditor(tunnel));
    act(() => ranges.current.setRanges([createRow('10.9.0.0/16')]));
    const keepsRange = () => expect(ranges.current.ranges[0].text).toBe('10.9.0.0/16');
    expect(await saveTwice(ranges, keepsRange)).toEqual({
      ...newer,
      tunnels: [{ ...newer.tunnels[0], routedPrefixes: ['10.9.0.0/16'] }],
    });

    const editor = render(() => useConditionsEditor(policy));
    act(() => editor.current.update((draft) => withConditions(draft, { wifiNames: [burrow] })));
    const keepsWifi = () => expect(editor.current.draft.conditions.wifiNames).toEqual([burrow]);
    expect(await saveTwice(editor, keepsWifi)).toEqual({
      ...newer,
      tunnels: [{ ...newer.tunnels[0], conditions: { ...tunnel.conditions, wifiNames: [burrow] } }],
    });

    const ruleEditor = render(() => useRuleEditor(rule));
    act(() => ruleEditor.current.update((draft) => ({ ...draft, name: 'Mine' })));
    const keepsName = () => expect(ruleEditor.current.draft.name).toBe('Mine');
    expect(await saveTwice(ruleEditor, keepsName)).toEqual({
      ...newer,
      rules: [{ ...rule, name: 'Mine' }],
    });

    const splitDns = render(() => useSplitDnsEditor(policy));
    act(() =>
      splitDns.current.update((draft) => ({
        ...draft,
        domains: [createRow('mine')],
        resolver: '192.168.1.1',
        path: 'local',
        localRuleId: rule.id,
        explicitLocalRule: true,
        tunnelId: undefined,
      })),
    );
    const keepsDomain = () => expect(splitDns.current.draft.domains[0].text).toBe('mine');
    expect(await saveTwice(splitDns, keepsDomain)).toMatchObject({
      snapshot: 'second',
      rules: newer.rules,
      splitDns: { suffixes: ['mine.'] },
    });
  });

  it('should keep a page open while a change waits for the daemon', async () => {
    const isKept = () => store.getState().userInterface.keptPages > 0;
    setPolicy(localNetworkAccess({ rules: [rule], tunnels: [tunnel] }));
    app.privateNetworks.setPolicy.mockResolvedValue({ type: 'error', error: 'failed' });

    const answer = deferred<NewestPolicy>();
    app.privateNetworks.readPolicy.mockReturnValue(answer.promise);
    const rules = render(useLocalRules);
    let switching: Promise<boolean>;
    await act(async () => {
      switching = rules.current.setEnabled(true);
      await Promise.resolve();
    });
    expect(rules.current.saving).toBe(true);
    expect(isKept()).toBe(true);
    await act(async () => {
      answer.resolve({ reconnected: false });
      await switching;
    });
    // There is nothing to lose on this page.
    expect(rules.current.errorText).toBe('Krtek’s service does not answer. This may not be saved.');
    expect(isKept()).toBe(false);

    app.privateNetworks.readPolicy.mockResolvedValue({ reconnected: false });
    const editor = render(() => useRuleEditor(rule));
    act(() => editor.current.update((draft) => ({ ...draft, name: 'Mine' })));
    await act(() => editor.current.save());
    expect(editor.current.errorText).toBe(
      'Krtek’s service does not answer. This may not be saved.',
    );
    act(() => editor.current.update((draft) => ({ ...draft, name: 'Mine too' })));
    expect(isKept()).toBe(true);
    act(() => root.render(null));
    expect(isKept()).toBe(false);
  });

  it('should replace after a conflict that the page has not been told about yet', async () => {
    setPolicy(localNetworkAccess({ tunnels: [tunnel] }));
    const newer = localNetworkAccess({
      snapshot: 'second',
      tunnels: [{ ...tunnel, routedPrefixes: ['10.7.0.0/16'] }],
    });
    const editor = render(() => useRangesEditor(tunnel));
    act(() => editor.current.setRanges([createRow('10.9.0.0/16')]));
    meetChange(newer);
    await act(() => editor.current.save());
    expect(editor.current.errorText).toMatch(/^This was also changed somewhere else/);
    // The store still has the settings from before.
    await act(() => editor.current.save());
    expect(saved()).toEqual({
      ...newer,
      tunnels: [{ ...tunnel, routedPrefixes: ['10.9.0.0/16'] }],
    });
  });

  it('should save again when the other change was taken back after a conflict', async () => {
    const policy = localNetworkAccess({ rules: [rule] });
    const theirs = { ...rule, name: 'Theirs' };
    const newer = localNetworkAccess({ snapshot: 'second', rules: [theirs] });
    setPolicy(policy);
    const editor = render(() => useRuleEditor(rule));
    act(() => editor.current.update((draft) => ({ ...draft, name: 'Mine' })));
    meetChange(newer);
    await act(() => editor.current.save());
    setPolicy(newer);
    // The same content and snapshot as before, but newer than the conflict.
    setPolicy({ ...policy });
    act(() => editor.current.update((draft) => ({ ...draft, name: 'Theirs' })));
    app.privateNetworks.setPolicy.mockClear();
    let closes: boolean | undefined;
    const save = () =>
      act(async () => {
        closes = await editor.current.save();
      });
    await save();
    expect(closes).toBe(false);
    await save();
    expect(closes).toBe(true);
    expect(saved()).toEqual({ ...policy, rules: [theirs] });
  });

  it('should add an edited rule again that was deleted meanwhile', async () => {
    setPolicy(localNetworkAccess({ rules: [rule] }));
    const editor = render(() => useRuleEditor(rule));
    act(() => editor.current.update((draft) => ({ ...draft, name: 'Mine' })));
    setPolicy(localNetworkAccess({ snapshot: 'second' }));
    await act(() => editor.current.save());
    expect(editor.current.errorText).toMatch(/^This was also changed somewhere else/);
    await act(() => editor.current.save());
    expect(saved().rules).toEqual([{ ...rule, name: 'Mine' }]);
  });

  it('should delete the tunnel that the user confirmed', async () => {
    const result = render(useWireGuardTunnel);
    const newer = localNetworkAccess({
      snapshot: 'second',
      tunnels: [{ ...tunnel, enabled: false }],
    });
    setPolicy(localNetworkAccess({ tunnels: [tunnel] }));
    app.privateNetworks.deleteTunnel
      .mockResolvedValueOnce({ type: 'error', error: 'conflict' })
      .mockResolvedValueOnce(success);
    app.privateNetworks.readPolicy.mockResolvedValue({ policy: newer, reconnected: false });
    let deleted: boolean | undefined;
    await act(async () => {
      deleted = await result.current.deleteTunnel(tunnel);
    });
    expect(deleted).toBe(true);
    expect(app.privateNetworks.deleteTunnel.mock.calls).toEqual([['first'], ['second']]);

    // Another tunnel is not what the user was asked about.
    app.privateNetworks.deleteTunnel.mockClear();
    expect(result.current.mustAskAgain).toBe(false);
    await act(() => result.current.deleteTunnel({ ...tunnel, importId: 'another' }));
    expect(result.current.mustAskAgain).toBe(true);
    expect(app.privateNetworks.deleteTunnel).not.toHaveBeenCalled();
    expect(result.current.errorText).toMatch(/^The WireGuard tunnel or local settings changed/);
  });

  it('should say why the tunnel was not deleted', async () => {
    const result = render(useWireGuardTunnel);
    setPolicy(localNetworkAccess({ tunnels: [tunnel] }));
    app.privateNetworks.deleteTunnel.mockResolvedValue({
      type: 'error',
      error: 'in-use-by-split-dns',
    });
    await act(() => result.current.deleteTunnel(tunnel));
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
    expect(result.current.errorText).toBe('This is not a WireGuard or AmneziaWG configuration.');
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

  it('should only offer to delete a second rule with the same ID', () => {
    setPolicy(localNetworkAccess({ rules: [rule, { ...rule, name: 'Twin' }] }));
    const { rules } = render(useLocalRules).current;
    expect(rules.map(({ canEdit }) => canEdit)).toEqual([true, false]);
    expect(rules[1].stateText).toBe('Damaged, so it is off. Delete it.');

    // Also behind more rules than there can be.
    const id = (index: number) => `00000000-0000-0000-0001-${`${index}`.padStart(12, '0')}`;
    const many = Array.from({ length: 64 }, (_, index) => localRule({ id: id(index) }));
    for (const last of [many[0], localRule({ id: id(64) })]) {
      setPolicy(localNetworkAccess({ rules: [...many, last] }));
      const shown = render(useLocalRules).current.rules;
      expect(shown[64]).toMatchObject({ canEdit: false, stateText: rules[1].stateText });
      expect(shown[63].canEdit).toBe(true);
    }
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
        hasTwin: false,
        canEdit: true,
        name: 'Home',
        rangesText: '192.168.1.0/24',
        networkText: 'Wi-Fi: Burrow',
        stateText: 'Forwarding',
      },
    ]);
    await act(() => result.current.setEnabled(true));
    expect(saved().enabled).toBe(true);
    await act(() => result.current.deleteRule(rule, false));
    expect(saved().rules).toEqual([]);
    // Still the same rule, whatever it was called in the question.
    app.privateNetworks.setPolicy.mockClear();
    await act(() => result.current.deleteRule({ ...rule, name: 'Before' }, false));
    expect(saved().rules).toEqual([]);
    expect(result.current.errorText).toBeUndefined();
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
    expect(render(useLocalRules).current).toMatchObject({
      canChange: true,
      conditionText: undefined,
    });
  });

  it('should not offer to change settings that it can not read', async () => {
    const result = render(useLocalRules);
    setPolicy('unreadable');
    expect(result.current).toMatchObject({ canChange: false, rules: [] });
    expect(result.current.conditionText).toMatch(/Update Krtek/);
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
