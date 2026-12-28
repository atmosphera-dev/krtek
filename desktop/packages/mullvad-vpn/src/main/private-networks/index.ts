import {
  daemonReturnTimeout,
  DnsCheckResult,
  ImportConfirmation,
  ImportConfirmResult,
  ImportError,
  ImportPreviewResult,
  ImportSource,
  LocalNetworkStatus,
  NewestPolicy,
  PingProbe,
  PrivateNetworkState,
  PrivateNetworkSupport,
  Support,
  ToolError,
  ToolRouteResult,
  unknownSupport,
  WireGuardStatus,
} from '../../shared/private-networks/types';
import { IpcMainEventChannel } from '../ipc-event-channel';
import { convertToImportConfiguration, unavailableLocalNetworkStatus } from './grpc-conversions';
import { readImportFile, readImportText, ReadQrCode } from './import-file';
import { ping } from './ping';
import type { PrivateNetworksRpc } from './rpc';

/**
 * What the daemon reports about the WireGuard tunnel and local network, for the time of one
 * connection to it. A new connection starts from nothing, since a restarted daemon counts its
 * revisions from the beginning.
 */
export default class PrivateNetworks {
  private stateValue: PrivateNetworkState = { support: unknownSupport };
  private connection = 0;
  private learned: Partial<PrivateNetworkSupport> = {};
  private waitingForDaemon = new Set<() => void>();

  public constructor(
    private rpc: PrivateNetworksRpc,
    private readQrCode: ReadQrCode,
    private notify: (state: PrivateNetworkState) => void,
    private sendPing: (address: string) => Promise<PingProbe> = ping,
  ) {}

  public get state(): PrivateNetworkState {
    return this.stateValue;
  }

  public registerIpcListeners() {
    const { privateNetworks, tools } = IpcMainEventChannel;
    privateNetworks.handleSetPolicy((policy) => this.rpc.setLocalNetworkAccess(policy));
    privateNetworks.handleDeleteTunnel((snapshot) => this.rpc.deleteTunnel(snapshot));
    privateNetworks.handleReadPolicy(() => this.readPolicy());
    privateNetworks.handlePreviewImport((source) => this.previewImport(source));
    privateNetworks.handleConfirmImport((confirmation) => this.confirmImport(confirmation));
    privateNetworks.handleCancelImport((draftId) => this.rpc.cancelImport(draftId));
    tools.handleInspectPingRoute((address) => this.inspectPingRoute(address));
    tools.handleRunDnsCheck((domain) => this.runDnsCheck(domain));
    tools.handlePing((address) => this.ping(address));
  }

  /** Call when a new event subscription starts. None of this may hold up the Mullvad part. */
  public onDaemonConnected = async () => {
    const connection = this.reset();
    const isCurrent = () => connection === this.connection;
    await Promise.all([
      this.rpc
        .getWireGuardStatus()
        .catch(() => undefined)
        .then((status) => isCurrent() && this.handleWireGuardStatus(status)),
      this.rpc
        .getLocalNetworkStatus()
        .catch(() => unavailableLocalNetworkStatus(0))
        .then((status) => isCurrent() && this.handleLocalNetworkStatus(status)),
      this.rpc
        .getSupport()
        .then(
          (support) => isCurrent() && this.update({ support: { ...support, ...this.learned } }),
        ),
    ]);
  };

  /** Call once the renderer knows that the daemon is there and has its settings. */
  public onDaemonReady = () => {
    this.waitingForDaemon.forEach((readAgain) => readAgain());
  };

  public onDaemonDisconnected = () => {
    this.reset();
  };

  /** Only a newer status counts. */
  public handleWireGuardStatus(status?: WireGuardStatus) {
    const latest = this.stateValue.wireGuardStatus;
    if (status && (latest === undefined || status.revision > latest.revision)) {
      this.update({ wireGuardStatus: status });
    }
  }

  /** The daemon repeats a revision when only details of it changed, as on Android. */
  public handleLocalNetworkStatus(status: LocalNetworkStatus) {
    const latest = this.stateValue.localNetworkStatus;
    if (latest === undefined || status.revision >= latest.revision) {
      this.update({ localNetworkStatus: status });
    }
  }

  private reset(): number {
    this.connection += 1;
    this.learned = {};
    this.stateValue = { support: unknownSupport };
    this.notify(this.stateValue);
    return this.connection;
  }

  private update(change: Partial<PrivateNetworkState>) {
    this.stateValue = { ...this.stateValue, ...change };
    this.notify(this.stateValue);
  }

  /** Asks the daemon for its settings, and once more whenever it comes back. */
  private readPolicy(): Promise<NewestPolicy> {
    return new Promise((resolve) => {
      const finish = (newest: NewestPolicy) => {
        clearTimeout(timeout);
        this.waitingForDaemon.delete(readAgain);
        resolve(newest);
      };
      const read = async (reconnected: boolean) => {
        const policy = await this.rpc.getLocalNetworkAccess().catch(() => undefined);
        if (policy !== undefined) {
          finish({ policy, reconnected });
        }
      };
      const readAgain = () => void read(true);
      const timeout = setTimeout(() => finish({ reconnected: false }), daemonReturnTimeout);
      this.waitingForDaemon.add(readAgain);
      void read(false);
    });
  }

  private async previewImport(source: ImportSource): Promise<ImportPreviewResult> {
    // Keys and files are left alone when nothing can be done with them.
    if (this.stateValue.support.importTunnel === 'unsupported') {
      return { type: 'error', error: 'unsupported' };
    }
    if (source.type === 'manual') {
      return this.learn('importTunnel', () => this.rpc.previewManualImport(source.input));
    }
    const read =
      source.type === 'text'
        ? readImportText(source.text)
        : await readImportFile(source.path, this.readQrCode);
    if (read.type === 'error') {
      return read;
    }
    try {
      const request = convertToImportConfiguration(read.value);
      return await this.learn('importTunnel', () => this.rpc.previewImport(request));
    } finally {
      read.value.fill(0);
    }
  }

  private confirmImport(confirmation: ImportConfirmation): Promise<ImportConfirmResult> {
    return this.learn('importTunnel', () => this.rpc.confirmImport(confirmation));
  }

  private inspectPingRoute(address: string): Promise<ToolRouteResult> {
    return this.learn('ping', () => this.rpc.inspectPingRoute(address));
  }

  private runDnsCheck(domain: string): Promise<DnsCheckResult> {
    return this.learn('dnsCheck', () => this.rpc.runDnsCheck(domain));
  }

  /**
   * Sends nothing to a blocked address, when the daemon doesn't know the call, or when the route
   * came from a former connection.
   */
  private async ping(address: string): Promise<PingProbe> {
    const connection = this.connection;
    const route = await this.inspectPingRoute(address);
    const isAllowed =
      route.type === 'success' ? route.value.kind !== 'blocked' : route.error !== 'unsupported';
    return isAllowed && connection === this.connection
      ? this.sendPing(address)
      : { outcome: 'unreachable', sent: false };
  }

  /** A real answer beats what was found out when connecting, but only for the same connection. */
  private async learn<
    R extends { type: 'success' } | { type: 'error'; error: ImportError | ToolError },
  >(feature: keyof PrivateNetworkSupport, call: () => Promise<R>): Promise<R> {
    const connection = this.connection;
    const result = await call();
    const support: Support | undefined =
      result.type === 'success'
        ? 'supported'
        : result.error === 'unsupported'
          ? 'unsupported'
          : undefined;
    if (support !== undefined && connection === this.connection) {
      this.learned = { ...this.learned, [feature]: support };
      if (support !== this.stateValue.support[feature]) {
        this.update({ support: { ...this.stateValue.support, [feature]: support } });
      }
    }
    return result;
  }
}
