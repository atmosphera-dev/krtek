import fs from 'fs/promises';
import os from 'os';
import path from 'path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import PrivateNetworks from '../../../src/main/private-networks';
import { readImportFile, readImportText } from '../../../src/main/private-networks/import-file';
import { parsePingOutput, ping, pingCommand } from '../../../src/main/private-networks/ping';
import type { PrivateNetworksRpc } from '../../../src/main/private-networks/rpc';
import {
  daemonReturnTimeout,
  DnsCheckResult,
  ImportSource,
  LocalNetworkStatus,
  maxImportBytes,
  PingProbe,
  PrivateNetworkSupport,
  ToolRouteResult,
  WireGuardStatus,
} from '../../../src/shared/private-networks/types';
import { deferred, importPreview, localNetworkAccess, toolRoute } from './fixtures';

type Handler = (argument: unknown) => Promise<unknown>;
const { handlers } = vi.hoisted(() => ({ handlers: new Map<string, unknown>() }));

// Keeps the handlers, so that a test can call them like the renderer does.
vi.mock('../../../src/main/ipc-event-channel', () => {
  const group = new Proxy(
    {},
    { get: (_target, name) => (handler: unknown) => handlers.set(String(name), handler) },
  );
  return { IpcMainEventChannel: { privateNetworks: group, tools: group } };
});

const call = (name: string, argument: unknown) => (handlers.get(name) as Handler)(argument);

const supported: PrivateNetworkSupport = {
  importTunnel: 'supported',
  deleteTunnel: 'supported',
  ping: 'supported',
  dnsCheck: 'supported',
};

const wireGuardStatus = (revision: number, lastHandshake = revision): WireGuardStatus => ({
  revision,
  state: { type: 'connected', lastHandshake },
});

const localStatus = (revision: number, observerAvailable = true): LocalNetworkStatus => ({
  revision,
  observerAvailable,
  forwarding: 'off',
  connectedWifi: { type: 'unknown', reason: 'not-on-wifi' },
  rules: [],
});

function createRpc(change: Partial<PrivateNetworksRpc> = {}): PrivateNetworksRpc {
  return {
    getWireGuardStatus: () => Promise.resolve(wireGuardStatus(1)),
    getLocalNetworkStatus: () => Promise.resolve(localStatus(1)),
    getSupport: () => Promise.resolve(supported),
    getLocalNetworkAccess: vi.fn(),
    setLocalNetworkAccess: vi.fn(),
    deleteTunnel: vi.fn(),
    previewImport: vi.fn(() =>
      Promise.resolve({ type: 'success' as const, value: importPreview() }),
    ),
    previewManualImport: vi.fn(),
    confirmImport: vi.fn(),
    cancelImport: vi.fn(),
    inspectPingRoute: vi.fn(),
    runDnsCheck: vi.fn(),
    ...change,
  };
}

const reply: PingProbe = { outcome: 'reply', sent: true, latencyMs: 1 };

function create(change: Partial<PrivateNetworksRpc> = {}) {
  const notify = vi.fn();
  const sendPing = vi.fn(() => Promise.resolve(reply));
  const rpc = createRpc(change);
  const privateNetworks = new PrivateNetworks(rpc, () => undefined, notify, sendPing);
  privateNetworks.registerIpcListeners();
  return { privateNetworks, rpc, notify, sendPing };
}

describe('Status of one daemon connection', () => {
  it('should read the first status and tell the renderer', async () => {
    const { privateNetworks, notify } = create();
    await privateNetworks.onDaemonConnected();
    expect(privateNetworks.state).toEqual({
      wireGuardStatus: wireGuardStatus(1),
      localNetworkStatus: localStatus(1),
      support: supported,
    });
    expect(notify).toHaveBeenLastCalledWith(privateNetworks.state);
  });

  it('should ignore a WireGuard status that is not newer', async () => {
    const { privateNetworks, notify } = create();
    await privateNetworks.onDaemonConnected();
    privateNetworks.handleWireGuardStatus(wireGuardStatus(5));
    notify.mockClear();
    privateNetworks.handleWireGuardStatus(wireGuardStatus(4, 99));
    privateNetworks.handleWireGuardStatus(wireGuardStatus(5, 99));
    privateNetworks.handleWireGuardStatus(undefined);
    expect(privateNetworks.state.wireGuardStatus).toEqual(wireGuardStatus(5));
    expect(notify).not.toHaveBeenCalled();
  });

  it('should ignore an older local status and accept the same revision', async () => {
    const { privateNetworks } = create();
    await privateNetworks.onDaemonConnected();
    privateNetworks.handleLocalNetworkStatus(localStatus(7));
    privateNetworks.handleLocalNetworkStatus(localStatus(6, false));
    expect(privateNetworks.state.localNetworkStatus).toEqual(localStatus(7));
    privateNetworks.handleLocalNetworkStatus(localStatus(7, false));
    expect(privateNetworks.state.localNetworkStatus).toEqual(localStatus(7, false));
  });

  it('should keep an event that overtakes the first status', async () => {
    const first = deferred<WireGuardStatus>();
    const { privateNetworks } = create({ getWireGuardStatus: () => first.promise });
    const connected = privateNetworks.onDaemonConnected();
    privateNetworks.handleWireGuardStatus(wireGuardStatus(20));
    first.resolve(wireGuardStatus(10));
    await connected;
    expect(privateNetworks.state.wireGuardStatus).toEqual(wireGuardStatus(20));
  });

  it('should start over with a new daemon and ignore answers from the old one', async () => {
    const old = deferred<WireGuardStatus>();
    const getWireGuardStatus = vi
      .fn<PrivateNetworksRpc['getWireGuardStatus']>()
      .mockReturnValueOnce(old.promise)
      .mockResolvedValue(wireGuardStatus(1));
    const { privateNetworks } = create({ getWireGuardStatus });
    const connected = privateNetworks.onDaemonConnected();
    privateNetworks.handleLocalNetworkStatus(localStatus(90));
    privateNetworks.onDaemonDisconnected();
    expect(privateNetworks.state.localNetworkStatus).toBeUndefined();
    expect(privateNetworks.state.support.importTunnel).toBe('unknown');
    await privateNetworks.onDaemonConnected();
    old.resolve(wireGuardStatus(70));
    await connected;
    expect(privateNetworks.state.wireGuardStatus).toEqual(wireGuardStatus(1));
    expect(privateNetworks.state.localNetworkStatus).toEqual(localStatus(1));
  });

  it('should ask for the first status until there is an answer', async () => {
    vi.useFakeTimers();
    try {
      const getWireGuardStatus = vi
        .fn<PrivateNetworksRpc['getWireGuardStatus']>()
        .mockRejectedValueOnce(new Error('on purpose'))
        // One that can't be read.
        .mockResolvedValueOnce(undefined)
        .mockResolvedValue(wireGuardStatus(3));
      const getLocalNetworkStatus = vi.fn(() => Promise.reject(new Error('on purpose')));
      const { privateNetworks } = create({ getWireGuardStatus, getLocalNetworkStatus });
      void privateNetworks.onDaemonConnected();
      await vi.advanceTimersByTimeAsync(0);
      expect(privateNetworks.state).toEqual({ support: supported });
      await vi.advanceTimersByTimeAsync(1500);
      expect(privateNetworks.state.wireGuardStatus).toEqual(wireGuardStatus(3));
      // An event brings the other one.
      expect(getLocalNetworkStatus).toHaveBeenCalledTimes(3);
      privateNetworks.handleLocalNetworkStatus(localStatus(5));
      await vi.runAllTimersAsync();
      expect(getLocalNetworkStatus).toHaveBeenCalledTimes(3);
      expect(getWireGuardStatus).toHaveBeenCalledTimes(3);
      expect(privateNetworks.state.localNetworkStatus).toEqual(localStatus(5));
    } finally {
      vi.useRealTimers();
    }
  });

  it('should not go on asking a daemon that is gone', async () => {
    vi.useFakeTimers();
    try {
      const getWireGuardStatus = vi.fn(() => Promise.reject(new Error('on purpose')));
      const { privateNetworks } = create({ getWireGuardStatus });
      void privateNetworks.onDaemonConnected();
      await vi.advanceTimersByTimeAsync(0);
      privateNetworks.onDaemonDisconnected();
      await vi.runAllTimersAsync();
      expect(getWireGuardStatus).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('should learn from a real call what the daemon supports', async () => {
    const { privateNetworks } = create({
      runDnsCheck: () => Promise.resolve({ type: 'error', error: 'unsupported' }),
      inspectPingRoute: () => Promise.resolve({ type: 'error', error: 'failed' }),
    });
    await privateNetworks.onDaemonConnected();
    await call('handleRunDnsCheck', 'nas.home');
    await call('handleInspectPingRoute', '10.0.0.1');
    expect(privateNetworks.state.support).toEqual({ ...supported, dnsCheck: 'unsupported' });
  });

  it('should keep what a real call showed when the first questions come back later', async () => {
    const asked = deferred<PrivateNetworkSupport>();
    const { privateNetworks } = create({
      getSupport: () => asked.promise,
      runDnsCheck: () => Promise.resolve({ type: 'success', value: [] }),
    });
    const connected = privateNetworks.onDaemonConnected();
    await call('handleRunDnsCheck', 'nas.home');
    asked.resolve({ ...supported, dnsCheck: 'unknown' });
    await connected;
    expect(privateNetworks.state.support).toEqual(supported);
  });

  it('should not learn from a call that a former daemon answers', async () => {
    const answer = deferred<DnsCheckResult>();
    const { privateNetworks } = create({ runDnsCheck: () => answer.promise });
    await privateNetworks.onDaemonConnected();
    const checked = call('handleRunDnsCheck', 'nas.home');
    privateNetworks.onDaemonDisconnected();
    answer.resolve({ type: 'error', error: 'unsupported' });
    expect(await checked).toEqual({ type: 'error', error: 'unsupported' });
    expect(privateNetworks.state.support.dnsCheck).toBe('unknown');
  });
});

describe('Settings read for a change that was not saved', () => {
  const lost = () => Promise.reject(new Error('No connection'));
  const read = (connection?: number) => call('handleReadPolicy', { connection });

  const connect = async (privateNetworks: PrivateNetworks) => {
    await privateNetworks.onDaemonConnected();
    privateNetworks.onDaemonReady();
  };

  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('should come from the daemon at once when it is there', async () => {
    const policy = localNetworkAccess();
    const refused = { type: 'error', error: 'conflict' } as const;
    const { privateNetworks } = create({
      getLocalNetworkAccess: () => Promise.resolve(policy),
      setLocalNetworkAccess: () => Promise.resolve(refused),
      deleteTunnel: () => Promise.resolve(refused),
    });
    await connect(privateNetworks);
    for (const send of ['handleSetPolicy', 'handleDeleteTunnel']) {
      const sent = (await call(send, undefined)) as { connection: number };
      expect(sent).toMatchObject(refused);
      expect(await read(sent.connection)).toEqual({ policy, reconnected: false });
    }
  });

  it('should tell that the daemon was away, also when it is back already', async () => {
    const policy = localNetworkAccess();
    const { privateNetworks } = create({
      getLocalNetworkAccess: () => Promise.resolve(policy),
      setLocalNetworkAccess: () => Promise.resolve({ type: 'error', error: 'failed' }),
    });
    await connect(privateNetworks);
    const { connection } = (await call('handleSetPolicy', policy)) as { connection: number };
    privateNetworks.onDaemonDisconnected();
    await connect(privateNetworks);
    expect(await read(connection)).toEqual({ policy, reconnected: true });
  });

  it('should wait until the renderer knows that the daemon is back', async () => {
    const policy = localNetworkAccess();
    const { privateNetworks } = create({
      getLocalNetworkAccess: () => Promise.resolve(policy),
    });
    const answered = vi.fn();
    void read(0).then(answered);
    await privateNetworks.onDaemonConnected();
    await vi.advanceTimersByTimeAsync(1);
    expect(answered).not.toHaveBeenCalled();
    privateNetworks.onDaemonReady();
    await vi.advanceTimersByTimeAsync(0);
    expect(answered).toHaveBeenCalledWith({ policy, reconnected: true });
  });

  it('should be read again when the daemon is back', async () => {
    const policy = localNetworkAccess();
    const getLocalNetworkAccess = vi
      .fn<PrivateNetworksRpc['getLocalNetworkAccess']>()
      .mockImplementationOnce(lost)
      .mockImplementationOnce(lost)
      .mockResolvedValue(policy);
    const { privateNetworks } = create({ getLocalNetworkAccess });
    await connect(privateNetworks);
    // The connection is lost, and the app hasn't noticed yet.
    const newest = read(1);
    await vi.advanceTimersByTimeAsync(daemonReturnTimeout / 2);
    await connect(privateNetworks);
    // Gone again before it could answer.
    await vi.advanceTimersByTimeAsync(1);
    await connect(privateNetworks);
    expect(await newest).toEqual({ policy, reconnected: true });
    privateNetworks.onDaemonReady();
    expect(getLocalNetworkAccess).toHaveBeenCalledTimes(3);
  });

  it('should be missing when the daemon stays away or never answers', async () => {
    for (const getLocalNetworkAccess of [lost, () => new Promise<never>(() => {})]) {
      await connect(create({ getLocalNetworkAccess }).privateNetworks);
      const newest = read(1);
      await vi.advanceTimersByTimeAsync(daemonReturnTimeout);
      expect(await newest).toEqual({ reconnected: false });
    }
  });
});

describe('Import contents', () => {
  const canary = 'PrivateKey = canary';
  let directory: string;

  beforeEach(async () => {
    directory = await fs.mkdtemp(path.join(os.tmpdir(), 'krtek-import-'));
  });
  afterEach(() => fs.rm(directory, { recursive: true }));

  const write = async (contents: string | Uint8Array) => {
    const file = path.join(directory, 'tunnel.conf');
    await fs.writeFile(file, contents);
    return file;
  };

  it('should reach the daemon and nothing else, and be cleared', async () => {
    let sent: Uint8Array | undefined;
    let sentText = '';
    const previewImport: PrivateNetworksRpc['previewImport'] = (request) => {
      sent = request.getConfiguration()!.getUtf8_asU8();
      sentText = new TextDecoder().decode(sent);
      return Promise.resolve({ type: 'success', value: importPreview() });
    };
    const outputs = (['log', 'info', 'warn', 'error', 'debug'] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => undefined),
    );
    const { privateNetworks, notify } = create({ previewImport });
    const sources: ImportSource[] = [
      { type: 'text', text: canary },
      { type: 'file', path: await write(canary) },
    ];
    for (const source of sources) {
      const result = await call('handlePreviewImport', source);
      expect(sentText).toBe(canary);
      expect(sent!.every((byte) => byte === 0)).toBe(true);
      expect(JSON.stringify([result, privateNetworks.state, notify.mock.calls])).not.toContain(
        'canary',
      );
    }
    outputs.forEach((output) => {
      expect(output).not.toHaveBeenCalled();
      output.mockRestore();
    });
  });

  it('should refuse text that is too large or not text before sending it', async () => {
    const { rpc } = create();
    const preview = (text: string) => call('handlePreviewImport', { type: 'text', text });
    const tooLarge = { type: 'error', error: 'input-too-large' };
    expect(await preview('x'.repeat(maxImportBytes + 1))).toEqual(tooLarge);
    expect(await preview('船'.repeat(maxImportBytes / 2))).toEqual(tooLarge);
    expect(await preview('\ud800')).toEqual({ type: 'error', error: 'invalid-input' });
    expect(rpc.previewImport).not.toHaveBeenCalled();
    expect(readImportText('x'.repeat(maxImportBytes)).type).toBe('success');
  });

  it('should not touch a file or keys for a daemon that can not import', async () => {
    const { privateNetworks, rpc } = create({
      getSupport: () => Promise.resolve({ ...supported, importTunnel: 'unsupported' }),
    });
    await privateNetworks.onDaemonConnected();
    const missing = { type: 'file', path: path.join(directory, 'missing.conf') };
    for (const source of [missing, { type: 'text', text: canary }]) {
      expect(await call('handlePreviewImport', source)).toEqual({
        type: 'error',
        error: 'unsupported',
      });
    }
    expect(rpc.previewImport).not.toHaveBeenCalled();
  });

  it('should read files up to the limit', async () => {
    const none = () => undefined;
    const atLimit = await readImportFile(await write('x'.repeat(maxImportBytes)), none);
    expect(atLimit.type === 'success' && atLimit.value.length).toBe(maxImportBytes);
    expect(await readImportFile(await write('x'.repeat(maxImportBytes + 1)), none)).toEqual({
      type: 'error',
      error: 'input-too-large',
    });
    const unreadable = { type: 'error', error: 'file-unreadable' };
    expect(await readImportFile(path.join(directory, 'missing.conf'), none)).toEqual(unreadable);
    expect(await readImportFile(directory, none)).toEqual(unreadable);
  });

  it('should read the code in a picture', async () => {
    const png = Uint8Array.of(0x89, 0x50, 0x4e, 0x47, ...new Array<number>(maxImportBytes).fill(1));
    const file = await write(png);
    const configuration = new TextEncoder().encode(canary);
    const readQrCode = vi.fn((picture: Buffer) =>
      picture.length === png.length ? configuration : undefined,
    );
    expect(await readImportFile(file, readQrCode)).toEqual({
      type: 'success',
      value: configuration,
    });
    expect(await readImportFile(file, () => undefined)).toEqual({
      type: 'error',
      error: 'no-qr-code',
    });

    // Nobody has looked for a code in this one.
    const large = Buffer.alloc(16 * 1024 * 1024 + 1);
    large.set(png.subarray(0, 4));
    readQrCode.mockClear();
    expect(await readImportFile(await write(large), readQrCode)).toEqual({
      type: 'error',
      error: 'picture-too-large',
    });
    expect(readQrCode).not.toHaveBeenCalled();
  });
});

describe('Ping', () => {
  it('should send one packet with the command of each system', () => {
    expect(pingCommand('10.4.200.1', 'linux')).toEqual({
      file: 'ping',
      args: ['-c', '1', '-W', '2', '10.4.200.1'],
    });
    expect(pingCommand('::1', 'linux').file).toBe('ping');
    expect(pingCommand('10.4.200.1', 'darwin').args).toEqual(['-c', '1', '-t', '2', '10.4.200.1']);
    expect(pingCommand('::1', 'darwin')).toEqual({ file: 'ping6', args: ['-c', '1', '::1'] });
    expect(pingCommand('::1', 'win32').args).toEqual(['-n', '1', '-w', '2000', '::1']);
  });

  it('should only count packets that are known to have left', () => {
    expect(parsePingOutput(true, '64 bytes: icmp_seq=1 ttl=64 time=14.2 ms')).toEqual({
      outcome: 'reply',
      sent: true,
      latencyMs: 14.2,
    });
    expect(parsePingOutput(true, 'Antwort von 10.0.0.1: Bytes=32 Zeit<1ms TTL=64')).toEqual({
      outcome: 'reply',
      sent: true,
      latencyMs: 1,
    });
    expect(parsePingOutput(false, '1 packets transmitted, 0 received')).toEqual({
      outcome: 'timeout',
      sent: true,
    });
    expect(parsePingOutput(false, 'ping: connect: Network is unreachable')).toEqual({
      outcome: 'unreachable',
      sent: false,
    });
  });

  it('should understand Windows in any language', () => {
    const counts = (received: number) =>
      `Pakete: Gesendet = 1, Empfangen = ${received}, Verloren = ${1 - received}`;
    expect(parsePingOutput(false, `Zeitueberschreitung.\n${counts(0)}\n(100% Verlust)`)).toEqual({
      outcome: 'timeout',
      sent: true,
    });
    expect(parsePingOutput(true, `Zielhost nicht erreichbar.\n${counts(1)}`)).toEqual({
      outcome: 'unreachable',
      sent: true,
    });
    expect(parsePingOutput(false, 'Ping-Anforderung konnte Host nicht finden.')).toEqual({
      outcome: 'unreachable',
      sent: false,
    });
  });

  it('should check the route again right before sending', async () => {
    const inspectPingRoute = vi.fn<PrivateNetworksRpc['inspectPingRoute']>();
    const { sendPing } = create({ inspectPingRoute });
    const blocked = toolRoute({ kind: 'blocked' });
    inspectPingRoute.mockResolvedValueOnce({ type: 'success', value: blocked });
    inspectPingRoute.mockResolvedValueOnce({ type: 'error', error: 'unsupported' });
    const nothing = { outcome: 'unreachable', sent: false };
    expect(await call('handlePing', '10.0.0.1')).toEqual(nothing);
    expect(await call('handlePing', '10.0.0.1')).toEqual(nothing);
    expect(sendPing).not.toHaveBeenCalled();
    inspectPingRoute.mockResolvedValueOnce({ type: 'success', value: toolRoute() });
    expect(await call('handlePing', '10.0.0.1')).toEqual(reply);
  });

  it('should not send a ping on the word of a former daemon', async () => {
    const answer = deferred<ToolRouteResult>();
    const { privateNetworks, sendPing } = create({ inspectPingRoute: () => answer.promise });
    const pinged = call('handlePing', '10.0.0.1');
    privateNetworks.onDaemonDisconnected();
    answer.resolve({ type: 'success', value: toolRoute() });
    expect(await pinged).toEqual({ outcome: 'unreachable', sent: false });
    expect(sendPing).not.toHaveBeenCalled();
  });

  it('should not start a program for anything but an address', async () => {
    for (const target of ['--help', 'example.com', '10.0.0.1 -f', '']) {
      expect(await ping(target)).toEqual({ outcome: 'unreachable', sent: false });
    }
  });
});
