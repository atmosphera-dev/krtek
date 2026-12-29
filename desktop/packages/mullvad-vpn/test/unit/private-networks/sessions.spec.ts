import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  canSaveImport,
  ImportCalls,
  importProblem,
  ImportSession,
} from '../../../src/renderer/features/private-networks/utils/import-session';
import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import { ruleFromDraft } from '../../../src/renderer/features/private-networks/utils/rule-draft';
import {
  isRuleEditorDirty,
  RuleEditor,
} from '../../../src/renderer/features/private-networks/utils/rule-editor';
import {
  DnsCheckSession,
  dnsLatency,
  dnsRoutes,
} from '../../../src/renderer/features/tools/utils/dns-check-session';
import {
  parsePingTarget,
  pingAddress,
  PingCalls,
  PingSession,
  summarizeProbes,
} from '../../../src/renderer/features/tools/utils/ping-session';
import {
  DnsCheckAnswer,
  ImportPreviewResult,
  ImportSource,
  PingProbe,
} from '../../../src/shared/private-networks/types';
import {
  binaryName,
  burrow,
  deferred,
  importPreview,
  localNetworkAccess,
  localRule,
  toolRoute,
} from './fixtures';

// The same cases as Android's HomeTunnelSettingsViewModelTest.
describe('Import', () => {
  const policy = localNetworkAccess();
  const source: ImportSource = { type: 'text', text: 'PrivateKey = canary' };
  const success = { type: 'success' as const, value: undefined };

  function create(change: Partial<ImportCalls> = {}) {
    const calls = {
      previewImport: vi.fn<ImportCalls['previewImport']>(() =>
        Promise.resolve({ type: 'success', value: importPreview() }),
      ),
      confirmImport: vi.fn<ImportCalls['confirmImport']>(() => Promise.resolve(success)),
      cancelImport: vi.fn<ImportCalls['cancelImport']>(() => Promise.resolve()),
    };
    Object.assign(calls, change);
    return { calls, session: new ImportSession(calls) };
  }

  it('should never hold what was pasted or typed', async () => {
    const { session, calls } = create();
    const states: string[] = [];
    session.subscribe(() => states.push(JSON.stringify(session.getState())));
    await session.preview(source);
    await session.confirm(policy);
    const input = {
      privateKey: 'canary',
      addresses: 'canary',
      dns: 'canary',
      mtu: 'canary',
      publicKey: 'canary',
      presharedKey: 'canary',
      allowedIps: 'canary',
      endpoint: 'canary',
      keepalive: 'canary',
    };
    calls.previewImport.mockRejectedValueOnce(new Error('canary'));
    await session.preview({ type: 'manual', input });
    expect(states.length).toBeGreaterThan(4);
    expect(states.join()).not.toContain('canary');
    expect(JSON.stringify(session)).not.toContain('canary');
    expect(session.getState().failure).toBe('unexpected');
  });

  it('should save after the review, with the ranges only if they changed', async () => {
    const { session, calls } = create();
    await session.preview(source);
    expect(session.getState().ranges.map(({ text }) => text)).toEqual(['192.168.0.0/16']);
    expect(await session.confirm(policy)).toBe(true);
    expect(calls.confirmImport).toHaveBeenLastCalledWith({ draftId: 'draft-1' });
    expect(session.getState().preview).toBeUndefined();

    await session.preview(source);
    session.setRanges([]);
    await session.confirm(policy);
    expect(calls.confirmImport).toHaveBeenLastCalledWith({
      draftId: 'draft-1',
      routedPrefixes: [],
    });
  });

  it('should send a suggested range, since the profile does not have it', async () => {
    const preview = importPreview({ routedPrefixes: [] });
    const { session, calls } = create({
      previewImport: () => Promise.resolve({ type: 'success', value: preview }),
    });
    await session.preview(source);
    await session.confirm(policy);
    expect(calls.confirmImport).toHaveBeenLastCalledWith({
      draftId: 'draft-1',
      routedPrefixes: ['10.8.0.0/24'],
    });
  });

  it('should not save ranges that have to be corrected', async () => {
    const { session, calls } = create();
    await session.preview(source);
    session.setRanges([createRow('0.0.0.0/0')]);
    expect(importProblem(session.getState(), policy)).toBe('default-route');
    expect(await session.confirm(policy)).toBe(false);
    expect(calls.confirmImport).not.toHaveBeenCalled();
  });

  it('should save complete split DNS settings together with the tunnel', async () => {
    const { session, calls } = create();
    await session.preview(source);
    session.setUseSplitDns(true, policy);
    expect(session.getState().splitDns).toMatchObject({ path: 'tunnel', resolver: '10.8.0.1' });
    expect(importProblem(session.getState(), policy)).toBe('split-dns-incomplete');
    session.updateSplitDns((draft) => ({ ...draft, domains: [createRow('home.arpa')] }));
    await session.confirm(policy);
    expect(calls.confirmImport.mock.lastCall?.[0].splitDns).toEqual({
      enabled: true,
      suffixes: ['home.arpa.'],
      resolver: '10.8.0.1',
      tunnel: {},
      path: 'tunnel',
    });
  });

  it('should not offer split DNS to a daemon that can not save it with the tunnel', async () => {
    const { session } = create();
    await session.preview(source);
    session.setUseSplitDns(true, { ...policy, supportsSplitDnsPaths: false });
    expect(session.getState().useSplitDns).toBe(false);
  });

  it('should release a draft that arrives after the user left', async () => {
    const late = deferred<ImportPreviewResult>();
    const { session, calls } = create({ previewImport: () => late.promise });
    const previewed = session.preview(source);
    expect(session.getState().previewing).toBe(true);
    session.cancel();
    expect(session.getState().previewing).toBe(false);
    late.resolve({ type: 'success', value: importPreview() });
    await previewed;
    await vi.waitFor(() => expect(calls.cancelImport).toHaveBeenCalledWith('draft-1'));
    expect(session.getState().preview).toBeUndefined();
  });

  it('should ignore a file that was chosen after the user left', async () => {
    const chosen = deferred<string | undefined>();
    const { session, calls } = create();
    expect(await session.previewFile(() => Promise.resolve(undefined))).toBe(false);
    const previewed = session.previewFile(() => chosen.promise);
    session.cancel();
    chosen.resolve('/home/user/tunnel.conf');
    expect(await previewed).toBe(false);
    expect(calls.previewImport).not.toHaveBeenCalled();
  });

  it('should release the reviewed draft only after a running confirmation', async () => {
    const confirmation = deferred<typeof success>();
    const { session, calls } = create({ confirmImport: () => confirmation.promise });
    await session.preview(source);
    const confirmed = session.confirm(policy);
    session.cancel();
    await Promise.resolve();
    expect(calls.cancelImport).not.toHaveBeenCalled();
    confirmation.resolve(success);
    await confirmed;
    await vi.waitFor(() => expect(calls.cancelImport).toHaveBeenCalledWith('draft-1'));
  });

  it('should keep the review after an error, except when the draft is gone', async () => {
    const { session, calls } = create();
    await session.preview(source);
    calls.confirmImport.mockResolvedValueOnce({ type: 'error', error: 'unavailable' });
    expect(await session.confirm(policy)).toBe(false);
    expect(session.getState()).toMatchObject({ failure: 'unavailable', saving: false });
    expect(canSaveImport(session.getState(), policy)).toBe(true);
    // Saving again replaces the other change.
    calls.confirmImport.mockResolvedValueOnce({ type: 'error', error: 'policy-changed' });
    await session.confirm(policy);
    expect(canSaveImport(session.getState(), policy)).toBe(true);
    calls.confirmImport.mockResolvedValueOnce({ type: 'error', error: 'preview-expired' });
    await session.confirm(policy);
    expect(canSaveImport(session.getState(), policy)).toBe(false);
    expect(calls.confirmImport).toHaveBeenCalledTimes(3);
  });

  it('should report an unsupported daemon like any other answer', async () => {
    const { session } = create({
      previewImport: () => Promise.resolve({ type: 'error', error: 'unsupported' }),
    });
    await session.preview(source);
    expect(session.getState()).toMatchObject({ failure: 'unsupported', previewing: false });
  });
});

// The same cases as Android's ConnectedWifiDraftTest.
describe('Rule editor', () => {
  const names = (editor: RuleEditor) => ruleFromDraft(editor.getState().draft)?.wifiNames;
  const pending = { type: 'unknown', reason: 'pending' } as const;

  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('should fill in the connected network exactly and only once', () => {
    const editor = new RuleEditor(localRule({ wifiNames: [] }));
    editor.fillConnectedWifi({ type: 'known', wifiName: binaryName });
    editor.fillConnectedWifi({ type: 'known', wifiName: binaryName });
    expect(names(editor)).toEqual([binaryName]);
    expect(isRuleEditorDirty(editor.getState())).toBe(true);
  });

  it('should say why there is no name, and not save a rule for any network', () => {
    const editor = new RuleEditor(localRule({ wifiNames: [] }));
    editor.fillConnectedWifi({ type: 'unknown', reason: 'not-on-wifi' });
    expect(editor.getState()).toMatchObject({ waitingForWifi: false, wifiProblem: 'not-on-wifi' });
    expect(ruleFromDraft(editor.getState().draft)).toBeUndefined();
    editor.onConnectedWifi({ type: 'known', wifiName: burrow });
    expect(ruleFromDraft(editor.getState().draft)).toBeUndefined();
  });

  it('should wait for a name, explain a delay and still fill it in', () => {
    const editor = new RuleEditor(localRule({ wifiNames: [] }));
    editor.fillConnectedWifi(pending);
    editor.update((draft) => ({ ...draft, name: 'Renamed' }));
    editor.onConnectedWifi(pending);
    expect(editor.getState()).toMatchObject({ waitingForWifi: true, wifiProblem: 'pending' });
    vi.runAllTimers();
    expect(editor.getState()).toMatchObject({ waitingForWifi: true, wifiProblem: 'timed-out' });
    editor.onConnectedWifi({ type: 'known', wifiName: burrow });
    expect(names(editor)).toEqual([burrow]);
    expect(editor.getState()).toMatchObject({ waitingForWifi: false, wifiProblem: undefined });
  });

  it('should not overwrite a name that was typed while waiting', () => {
    const editor = new RuleEditor(localRule({ wifiNames: [] }));
    editor.fillConnectedWifi(pending);
    editor.update((draft) => ({ ...draft, wifiNames: [createRow('Shed')] }));
    editor.onConnectedWifi({ type: 'known', wifiName: burrow });
    vi.runAllTimers();
    expect(editor.getState().draft.wifiNames.map(({ text }) => text)).toEqual(['Shed']);
    expect(editor.getState().wifiProblem).toBeUndefined();
  });

  it('should stop its clock when the editor closes', () => {
    const editor = new RuleEditor();
    editor.fillConnectedWifi(undefined);
    editor.dispose();
    expect(vi.getTimerCount()).toBe(0);
  });
});

const answer = (change: Partial<DnsCheckAnswer> = {}): DnsCheckAnswer => ({
  ipv6: false,
  outcome: 'response',
  responseCode: 0,
  addresses: ['192.0.2.10'],
  latencyMs: 1,
  server: '192.0.2.53',
  route: toolRoute({ kind: 'system-dns' }),
  ...change,
});

// The same cases as Android's ToolsViewModelTest and ToolRunnersTest.
describe('Ping', () => {
  const reply: PingProbe = { outcome: 'reply', sent: true, latencyMs: 14.2 };

  function create(change: Partial<PingCalls> = {}) {
    const calls = {
      inspectPingRoute: vi.fn<PingCalls['inspectPingRoute']>(() =>
        Promise.resolve({ type: 'success', value: toolRoute() }),
      ),
      runDnsCheck: vi.fn<PingCalls['runDnsCheck']>(() =>
        Promise.resolve({ type: 'success', value: [answer()] }),
      ),
      ping: vi.fn<PingCalls['ping']>(() => Promise.resolve(reply)),
    };
    Object.assign(calls, change);
    return { calls, session: new PingSession(calls) };
  }

  it('should accept addresses and names without looking them up', () => {
    expect(parsePingTarget(' 10.4.200.1 ')).toEqual({ type: 'address', address: '10.4.200.1' });
    expect(parsePingTarget('::1')).toEqual({ type: 'address', address: '::1' });
    expect(parsePingTarget('Nas.Home.')).toEqual({ type: 'domain', domain: 'nas.home' });
    for (const invalid of [
      '',
      '--help',
      'a b',
      'example.com:53',
      'https://example.com',
      'a..b',
      '.home',
    ]) {
      expect(parsePingTarget(invalid), invalid).toBeUndefined();
    }
  });

  it('should ping an address four times and forget it when the text changes', async () => {
    const { session, calls } = create();
    session.edit('192.0.2.10');
    await session.start();
    expect(calls.runDnsCheck).not.toHaveBeenCalled();
    expect(session.getState()).toMatchObject({
      running: false,
      destination: '192.0.2.10',
      probes: [reply, reply, reply, reply],
    });
    session.edit('192.0.2.20');
    expect(session.getState().probes).toEqual([]);
    expect(session.getState().route).toBeUndefined();
  });

  it('should send nothing to a blocked address', async () => {
    const blocked = toolRoute({ kind: 'blocked', blockReason: 'wireguard-off' });
    const { session, calls } = create({
      inspectPingRoute: () => Promise.resolve({ type: 'success', value: blocked }),
    });
    session.edit('192.168.1.20');
    await session.start();
    expect(calls.ping).not.toHaveBeenCalled();
    expect(session.getState()).toMatchObject({ route: blocked, running: false });
  });

  it('should send nothing when the daemon can not tell the route', async () => {
    const unsupported = { type: 'error', error: 'unsupported' } as const;
    const { session, calls } = create({
      inspectPingRoute: () => Promise.resolve(unsupported),
      runDnsCheck: () => Promise.resolve(unsupported),
    });
    for (const target of ['192.168.1.20', 'nas.home']) {
      session.edit(target);
      await session.start();
      expect(session.getState()).toMatchObject({ message: 'unsupported', running: false });
    }
    expect(calls.ping).not.toHaveBeenCalled();
  });

  it('should stop when the route changes and keep the replies from before', async () => {
    let reads = 0;
    const { session } = create({
      inspectPingRoute: () =>
        Promise.resolve({
          type: 'success',
          value: toolRoute({ networkHandle: ++reads < 5 ? 0 : 7 }),
        }),
    });
    session.edit('192.0.2.10');
    await session.start();
    expect(session.getState()).toMatchObject({ probes: [reply], message: 'network-changed' });
  });

  it('should keep the replies when it is stopped', async () => {
    const pending = deferred<PingProbe>();
    const { session, calls } = create();
    calls.ping.mockResolvedValueOnce(reply).mockReturnValueOnce(pending.promise);
    session.edit('192.0.2.10');
    const started = session.start();
    await vi.waitFor(() => expect(calls.ping).toHaveBeenCalledTimes(2));
    session.stop();
    pending.resolve(reply);
    await started;
    expect(session.getState()).toMatchObject({ probes: [reply], running: false });
    expect(calls.ping).toHaveBeenCalledTimes(2);
  });

  it('should explain a name that has no address', async () => {
    const { session, calls } = create();
    session.edit('nas.home');
    calls.runDnsCheck.mockResolvedValueOnce({ type: 'success', value: [] });
    await session.start();
    expect(session.getState().message).toBe('lookup-failed');
    const route = toolRoute({ kind: 'blocked', blockReason: 'private-dns' });
    calls.runDnsCheck.mockResolvedValueOnce({
      type: 'success',
      value: [answer({ outcome: 'blocked', responseCode: undefined, addresses: [], route })],
    });
    await session.start();
    expect(session.getState().message).toBe('private-dns');
    expect(calls.ping).not.toHaveBeenCalled();
  });

  it('should use the first successful answer', () => {
    const ipv6 = answer({ ipv6: true, addresses: ['2001:DB8::1'] });
    expect(pingAddress([answer(), ipv6])).toBe('192.0.2.10');
    expect(pingAddress([answer({ responseCode: 2 }), ipv6])).toBe('2001:db8::1');
    expect(pingAddress([answer({ outcome: 'blocked' })])).toBeUndefined();
  });

  it('should count only what was sent', () => {
    const timeout: PingProbe = { outcome: 'timeout', sent: true };
    const unreachable: PingProbe = { outcome: 'unreachable', sent: false };
    expect(summarizeProbes([reply, timeout, unreachable])).toEqual({
      sent: 2,
      received: 1,
      loss: 50,
      averageMs: 14.2,
    });
    expect(summarizeProbes([unreachable])).toMatchObject({ sent: 0, loss: undefined });
    expect(summarizeProbes([timeout])).toMatchObject({ loss: 100, averageMs: undefined });
  });
});

describe('DNS check', () => {
  it('should ask the daemon again after the name changed', async () => {
    const run = vi.fn(() => Promise.resolve({ type: 'success' as const, value: [answer()] }));
    const session = new DnsCheckSession(run);
    session.edit('nas.home');
    await session.start();
    expect(session.getState().answers).toEqual([answer()]);
    session.edit('new.home');
    expect(session.getState().answers).toBeUndefined();
    await session.start();
    expect(run.mock.calls).toEqual([['nas.home'], ['new.home']]);
    session.edit('10.0.0.1');
    await session.start();
    expect(session.getState().invalid).toBe(true);
    expect(run).toHaveBeenCalledTimes(2);
  });

  it('should show one route unless the questions went different ways', () => {
    const viaTunnel = answer({ ipv6: true, latencyMs: 3, route: toolRoute({ kind: 'wireguard' }) });
    expect(dnsRoutes([answer(), answer({ ipv6: true })])).toEqual([
      { route: answer().route, server: '192.0.2.53', ipv6: undefined },
    ]);
    expect(dnsRoutes([answer(), viaTunnel]).map(({ ipv6 }) => ipv6)).toEqual([false, true]);
    expect(dnsLatency([answer(), viaTunnel])).toBe(3);
    expect(dnsLatency([answer({ server: undefined })])).toBeUndefined();
  });
});
