import { randomUUID } from 'crypto';

import { IpcMainEventChannel } from '../../../src/main/ipc-event-channel';
import {
  ImportPreview,
  ImportPreviewResult,
  ImportSource,
  LocalNetworkAccess,
  PrivateNetworkState,
  WireGuardTunnel,
} from '../../../src/shared/private-networks/types';

const wifiName = Buffer.from('Burrow').toString('hex');

/**
 * Stands in for the daemon in the mocked tests. It keeps settings, saves by compare and set, and
 * imports any text that has a private key. A test can still answer single calls itself with
 * `util.ipc.privateNetworks.<call>.handle(...)`, and send any status with `notify`.
 */
export class FakePrivateNetworks {
  public policy: LocalNetworkAccess = {
    snapshot: '1',
    enabled: false,
    rules: [],
    skipLocalRulesForExcludedApps: true,
    splitDns: { enabled: false, suffixes: [] },
    tunnels: [],
    supportsSplitDnsPaths: true,
  };

  private draft?: { preview: ImportPreview; snapshot: string };
  private revision = 1;

  /** `onPolicyChange` has to send the new settings to the renderer, like the daemon does. */
  public constructor(private onPolicyChange: () => void) {}

  public get state(): PrivateNetworkState {
    const [tunnel] = this.policy.tunnels;
    return {
      wireGuardStatus: {
        revision: this.revision,
        state: tunnel?.enabled
          ? { type: 'connected', lastHandshake: Date.now() }
          : { type: 'inactive' },
        network: { transport: 'wifi', wifiName, addresses: ['192.168.1.23/24'] },
      },
      localNetworkStatus: {
        revision: this.revision,
        observerAvailable: true,
        forwarding: this.policy.enabled ? 'active' : 'off',
        connectedWifi: { type: 'known', wifiName },
        rules: this.policy.rules.map((rule) => ({ id: rule.id, state: this.ruleState(rule) })),
        splitDns: this.policy.splitDns.enabled ? 'active' : 'off',
        localGuard: this.policy.enabled ? 'system' : 'closed',
      },
      support: {
        importTunnel: 'supported',
        deleteTunnel: 'supported',
        ping: 'supported',
        dnsCheck: 'supported',
      },
    };
  }

  public registerIpcListeners() {
    const { privateNetworks, tools } = IpcMainEventChannel;
    privateNetworks.handleSetPolicy((policy) => {
      if (policy.snapshot !== this.policy.snapshot) {
        return Promise.resolve({ type: 'error', error: 'conflict' });
      }
      this.save(policy);
      return Promise.resolve({ type: 'success', value: undefined });
    });
    privateNetworks.handleDeleteTunnel((snapshot) => {
      if (snapshot !== this.policy.snapshot) {
        return Promise.resolve({ type: 'error', error: 'conflict' });
      } else if (this.policy.splitDns.enabled && this.policy.splitDns.tunnel) {
        return Promise.resolve({ type: 'error', error: 'in-use-by-split-dns' });
      }
      this.save({ ...this.policy, tunnels: [] });
      return Promise.resolve({ type: 'success', value: undefined });
    });
    privateNetworks.handleReadPolicy(() =>
      Promise.resolve({ policy: this.policy, reconnected: false }),
    );
    privateNetworks.handlePreviewImport((source) => Promise.resolve(this.previewImport(source)));
    privateNetworks.handleConfirmImport(({ draftId, routedPrefixes, splitDns }) => {
      const draft = this.draft;
      if (draft?.preview.draftId !== draftId) {
        return Promise.resolve({ type: 'error', error: 'preview-expired' });
      }
      // Like the daemon, which saves it when asked again.
      if (draft.snapshot !== this.policy.snapshot) {
        draft.snapshot = this.policy.snapshot;
        return Promise.resolve({ type: 'error', error: 'policy-changed' });
      }
      this.draft = undefined;
      const [replaced] = this.policy.tunnels;
      const tunnel = importedTunnel(draft.preview, replaced?.id ?? randomUUID(), routedPrefixes);
      this.save({
        ...this.policy,
        tunnels: [tunnel],
        splitDns: splitDns ? { ...splitDns, tunnel: { id: tunnel.id } } : this.policy.splitDns,
      });
      return Promise.resolve({ type: 'success', value: undefined });
    });
    privateNetworks.handleCancelImport((draftId) => {
      if (this.draft?.preview.draftId === draftId) {
        this.draft = undefined;
      }
      return Promise.resolve();
    });

    const route = {
      kind: 'direct',
      blockReason: 'unspecified',
      interfaceName: 'wlp2s0',
      wifiName: 'Burrow',
      transport: 'wifi',
      captureEpoch: 0,
      networkHandle: 0,
    } as const;
    tools.handleInspectPingRoute(() => Promise.resolve({ type: 'success', value: route }));
    tools.handleRunDnsCheck(() =>
      Promise.resolve({
        type: 'success',
        value: [false, true].map((ipv6) => ({
          ipv6,
          outcome: 'response',
          responseCode: 0,
          addresses: ipv6 ? [] : ['192.168.1.20'],
          latencyMs: 23,
          server: '192.168.1.1',
          route: { ...route, kind: 'system-dns' },
        })),
      }),
    );
    tools.handlePing(() => Promise.resolve({ outcome: 'reply', sent: true, latencyMs: 21.6 }));
  }

  private ruleState(rule: LocalNetworkAccess['rules'][number]) {
    if (!this.policy.enabled) {
      return { type: 'inactive', reason: 'policy-off' } as const;
    } else if (!rule.enabled) {
      return { type: 'inactive', reason: 'rule-off' } as const;
    }
    return rule.wifiNames.length === 0 || rule.wifiNames.includes(wifiName)
      ? ({ type: 'forwarding' } as const)
      : ({ type: 'inactive', reason: 'different-wifi' } as const);
  }

  private save(policy: LocalNetworkAccess) {
    this.revision += 1;
    this.policy = { ...policy, snapshot: `${this.revision}` };
    this.onPolicyChange();
    IpcMainEventChannel.privateNetworks.notify?.(this.state);
  }

  private previewImport(source: ImportSource): ImportPreviewResult {
    const isValid =
      source.type === 'text'
        ? /^\s*PrivateKey\s*=/m.test(source.text)
        : source.type === 'file' || source.input.privateKey !== '';
    if (!isValid) {
      return { type: 'error', error: 'invalid-input' };
    }
    const preview: ImportPreview = {
      draftId: randomUUID(),
      routedPrefixes: [],
      peerAllowedIps: ['0.0.0.0/0'],
      addresses: ['10.8.0.2/32'],
      endpointHost: 'vpn.example.net',
      endpointPort: 51820,
      dnsServers: ['10.8.0.1'],
      dnsSearch: [],
      amneziaWg: source.type === 'text' && /^\s*Jc\s*=/m.test(source.text),
      ignored: [],
    };
    this.draft = { preview, snapshot: this.policy.snapshot };
    return { type: 'success', value: preview };
  }
}

function importedTunnel(
  preview: ImportPreview,
  id: string,
  routedPrefixes?: string[],
): WireGuardTunnel {
  return {
    ...preview,
    id,
    importId: randomUUID(),
    enabled: false,
    routeThroughMullvad: false,
    routedPrefixes: routedPrefixes ?? preview.routedPrefixes,
    conditions: { enabled: false, mode: 'pause-on-match', wifiNames: [], cidrs: [] },
  };
}
