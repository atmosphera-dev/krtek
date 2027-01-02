import * as grpc from '@grpc/grpc-js';
import { Empty } from 'google-protobuf/google/protobuf/empty_pb.js';
import {
  ManagementServiceClient,
  ManagementServiceService,
} from 'management-interface/management-interface';
import * as grpcTypes from 'management-interface/management-interface/grpc-types';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { DaemonRpc } from '../../../src/main/daemon-rpc';
import { LocalNetworkAccess } from '../../../src/shared/private-networks/types';
import { secretRef, tunnelId } from './fixtures';

// Skips the check that an administrator owns the socket.
vi.mock('electron', () => ({ app: { commandLine: { hasSwitch: () => true } } }));

let address = '';

class TestDaemonRpc extends DaemonRpc {
  public createClient() {
    return new ManagementServiceClient(address, grpc.credentials.createInsecure());
  }
}

type Reply<T> = (error: Partial<grpc.ServiceError> | null, response?: T) => void;

/** The least that the app needs to read settings. */
function settingsWith(policy: grpcTypes.LocalNetworkAccess): grpcTypes.Settings {
  const accessMethod = (change: (method: grpcTypes.AccessMethod) => void) => {
    const method = new grpcTypes.AccessMethod();
    change(method);
    const setting = new grpcTypes.AccessMethodSetting();
    setting.setId(new grpcTypes.UUID());
    setting.setAccessMethod(method);
    return setting;
  };
  const { Direct, Bridges, EncryptedDnsProxy, DomainFronting } = grpcTypes.AccessMethod;
  const accessMethods = new grpcTypes.ApiAccessMethodSettings();
  accessMethods.setDirect(accessMethod((method) => method.setDirect(new Direct())));
  accessMethods.setMullvadBridges(accessMethod((method) => method.setBridges(new Bridges())));
  accessMethods.setEncryptedDnsProxy(
    accessMethod((method) => method.setEncryptedDnsProxy(new EncryptedDnsProxy())),
  );
  accessMethods.setDomainFronting(
    accessMethod((method) => method.setDomainFronting(new DomainFronting())),
  );
  const settings = new grpcTypes.Settings();
  settings.setTunnelOptions(new grpcTypes.TunnelOptions());
  settings.setApiAccessMethods(accessMethods);
  settings.setLocalNetworkAccess(policy);
  return settings;
}

/** A daemon that compares and sets like the real one, and knows no other new calls. */
class TestDaemon {
  public readonly server = new grpc.Server();
  public readonly updates: grpcTypes.LocalNetworkPolicyUpdate[] = [];
  public policy = new grpcTypes.LocalNetworkAccess();

  public start(calls: Record<string, unknown> = {}): Promise<number> {
    this.server.addService(ManagementServiceService, {
      getSettings: (_call: unknown, reply: Reply<grpcTypes.Settings>) =>
        reply(null, settingsWith(this.policy)),
      setLocalNetworkAccess: this.setPolicy,
      ...calls,
    } as unknown as grpc.UntypedServiceImplementation);
    return new Promise((resolve, reject) =>
      this.server.bindAsync(
        '127.0.0.1:0',
        grpc.ServerCredentials.createInsecure(),
        (error, port) => (error ? reject(error) : resolve(port)),
      ),
    );
  }

  private setPolicy = (
    call: { request: grpcTypes.LocalNetworkPolicyUpdate },
    reply: Reply<Empty>,
  ) => {
    this.updates.push(call.request);
    const expected = call.request.getExpected()!.serializeBinary();
    if (Buffer.compare(expected, this.policy.serializeBinary()) !== 0) {
      reply({ code: grpc.status.ABORTED, message: 'canary' });
    } else {
      this.policy = call.request.getPolicy()!;
      reply(null, new Empty());
    }
  };
}

describe('Daemon calls', () => {
  let daemon: TestDaemon;
  let rpc: DaemonRpc;

  const start = async (calls?: Record<string, unknown>) => {
    address = `127.0.0.1:${await daemon.start(calls)}`;
    rpc = new TestDaemonRpc();
    await rpc.connect();
  };

  const readPolicy = async () => (await rpc.getSettings()).localNetworkAccess as LocalNetworkAccess;

  beforeEach(() => {
    daemon = new TestDaemon();
    const tunnel = new grpcTypes.HomeTunnel();
    tunnel.setId(tunnelId);
    tunnel.setSecretRef(secretRef);
    tunnel.setPeerPublicKey(new Uint8Array(32).fill(9));
    daemon.policy.setHomeTunnelsList([tunnel]);
  });

  afterEach(() => {
    rpc.disconnect();
    daemon.server.forceShutdown();
  });

  it('should keep the public key and the key reference in the main process', async () => {
    await start();
    const settings = await rpc.getSettings();
    expect((settings.localNetworkAccess as LocalNetworkAccess).tunnels[0].id).toBe(tunnelId);
    const publicKey = daemon.policy.getHomeTunnelsList()[0].getPeerPublicKey_asB64();
    expect(JSON.stringify(settings)).not.toContain(publicKey);
    expect(JSON.stringify(settings)).not.toContain(secretRef);
  });

  it('should save a change once and report what the daemon thinks of it', async () => {
    await start();
    const policy = await readPolicy();
    const stored = daemon.policy;
    expect(await rpc.setLocalNetworkAccess({ ...policy, enabled: true })).toEqual({
      type: 'success',
      value: undefined,
    });
    expect(daemon.updates).toHaveLength(1);
    expect(daemon.updates[0].getExpected()!.serializeBinary()).toEqual(stored.serializeBinary());
    expect(daemon.policy.getHomeTunnelsList()[0].getSecretRef()).toBe(secretRef);

    // The daemon has new settings that the app hasn't heard of yet.
    const conflict = { type: 'error', error: 'conflict' };
    expect(await rpc.setLocalNetworkAccess({ ...policy, enabled: false })).toEqual(conflict);
    expect(daemon.updates).toHaveLength(2);

    // Now the app knows, so it doesn't even ask.
    const newest = (await rpc.getLocalNetworkAccess()) as LocalNetworkAccess;
    expect(newest.enabled).toBe(true);
    expect(await rpc.setLocalNetworkAccess({ ...policy, enabled: false })).toEqual(conflict);
    expect(await rpc.deleteTunnel(policy.snapshot)).toEqual(conflict);
    expect(daemon.updates).toHaveLength(2);
    expect(daemon.policy.getEnabled()).toBe(true);

    // The same change works in the settings that were just read.
    const again = await rpc.setLocalNetworkAccess({ ...newest, enabled: false });
    expect(again.type).toBe('success');
    expect(daemon.policy.getEnabled()).toBe(false);
  });

  it('should treat a daemon without the new calls as normal', async () => {
    await start();
    const { snapshot } = await readPolicy();
    const unsupported = { type: 'error', error: 'unsupported' };
    const request = new grpcTypes.HomeImportRequest();
    expect(await rpc.getSupport()).toEqual({
      importTunnel: 'unsupported',
      deleteTunnel: 'unsupported',
      ping: 'unsupported',
      dnsCheck: 'unsupported',
    });
    expect(await rpc.previewImport(request)).toEqual(unsupported);
    expect(await rpc.confirmImport({ draftId: 'draft' })).toEqual(unsupported);
    expect(await rpc.deleteTunnel(snapshot)).toEqual(unsupported);
    expect(await rpc.inspectPingRoute('10.0.0.1')).toEqual(unsupported);
    expect(await rpc.runDnsCheck('nas.home')).toEqual(unsupported);
    await expect(rpc.cancelImport('draft')).resolves.toBeUndefined();
  });

  it('should recognize calls by how they refuse an empty request', async () => {
    const refuse = (_call: unknown, reply: Reply<never>) =>
      reply({ code: grpc.status.INVALID_ARGUMENT });
    await start({ previewHomeImport: refuse, runDnsCheck: refuse });
    expect(await rpc.getSupport()).toEqual({
      importTunnel: 'supported',
      deleteTunnel: 'unsupported',
      ping: 'unsupported',
      dnsCheck: 'supported',
    });
  });

  it('should not pass on what the daemon says about an import', async () => {
    await start({
      previewHomeImport: (_call: unknown, reply: Reply<never>) =>
        reply({ code: grpc.status.INVALID_ARGUMENT, message: 'PrivateKey = canary' }),
    });
    const result = await rpc.previewImport(new grpcTypes.HomeImportRequest());
    expect(result).toEqual({ type: 'error', error: 'invalid-input' });
  });

  it('should read the preview of an import, or that it was refused', async () => {
    const draft = new grpcTypes.HomeImportDraft();
    draft.setId('draft');
    const preview = new grpcTypes.HomeImportPreview();
    preview.setDraft(draft);
    preview.setEndpointHost('vpn.example.net');
    const accepted = new grpcTypes.HomeImportResult();
    accepted.setDraft(preview);
    const refusal = new grpcTypes.HomeImportRefusal();
    refusal.setReason(grpcTypes.HomeImportRefusal.Reason.DAMAGED);
    const refused = new grpcTypes.HomeImportResult();
    refused.setRefusal(refusal);
    const answers = [accepted, refused, new grpcTypes.HomeImportResult()];
    await start({
      previewHomeImport: (_call: unknown, reply: Reply<grpcTypes.HomeImportResult>) =>
        reply(null, answers.shift()),
    });
    const ask = () => rpc.previewImport(new grpcTypes.HomeImportRequest());
    expect(await ask()).toMatchObject({
      type: 'success',
      value: { draftId: 'draft', endpointHost: 'vpn.example.net' },
    });
    expect(await ask()).toEqual({ type: 'error', error: 'link-damaged' });
    expect(await ask()).toEqual({ type: 'error', error: 'unexpected' });
  });

  it('should answer without a connection', async () => {
    await start();
    const policy = await readPolicy();
    rpc.disconnect();
    expect(await rpc.setLocalNetworkAccess(policy)).toEqual({ type: 'error', error: 'failed' });
    await expect(rpc.getLocalNetworkAccess()).rejects.toThrow();
    expect((await rpc.getSupport()).importTunnel).toBe('unknown');
  });
});
