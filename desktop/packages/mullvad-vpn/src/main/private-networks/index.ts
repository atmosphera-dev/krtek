import {
  DnsCheckResult,
  ImportConfirmation,
  ImportConfirmResult,
  ImportPreviewResult,
  ImportSource,
  LocalNetworkStatus,
  PrivateNetworkState,
  PrivateNetworkSupport,
  Support,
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

  public constructor(
    private rpc: PrivateNetworksRpc,
    private readQrCode: ReadQrCode,
    private notify: (state: PrivateNetworkState) => void,
  ) {}

  public get state(): PrivateNetworkState {
    return this.stateValue;
  }

  public registerIpcListeners() {
    const { privateNetworks, tools } = IpcMainEventChannel;
    privateNetworks.handleSetPolicy((policy) => this.rpc.setLocalNetworkAccess(policy));
    privateNetworks.handleDeleteTunnel((snapshot) => this.rpc.deleteTunnel(snapshot));
    privateNetworks.handlePreviewImport((source) => this.previewImport(source));
    privateNetworks.handleConfirmImport((confirmation) => this.confirmImport(confirmation));
    privateNetworks.handleCancelImport((draftId) => this.rpc.cancelImport(draftId));
    tools.handleInspectPingRoute((address) => this.inspectPingRoute(address));
    tools.handleRunDnsCheck((domain) => this.runDnsCheck(domain));
    tools.handlePing(ping);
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
      this.rpc.getSupport().then((support) => isCurrent() && this.update({ support })),
    ]);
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
    this.stateValue = { support: unknownSupport };
    this.notify(this.stateValue);
    return this.connection;
  }

  private update(change: Partial<PrivateNetworkState>) {
    this.stateValue = { ...this.stateValue, ...change };
    this.notify(this.stateValue);
  }

  private async previewImport(source: ImportSource): Promise<ImportPreviewResult> {
    if (source.type === 'manual') {
      return this.learn('importTunnel', await this.rpc.previewManualImport(source.input));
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
      return this.learn('importTunnel', await this.rpc.previewImport(request));
    } finally {
      read.value.fill(0);
    }
  }

  private async confirmImport(confirmation: ImportConfirmation): Promise<ImportConfirmResult> {
    return this.learn('importTunnel', await this.rpc.confirmImport(confirmation));
  }

  private async inspectPingRoute(address: string): Promise<ToolRouteResult> {
    return this.learn('ping', await this.rpc.inspectPingRoute(address));
  }

  private async runDnsCheck(domain: string): Promise<DnsCheckResult> {
    return this.learn('dnsCheck', await this.rpc.runDnsCheck(domain));
  }

  /** A real answer beats what was found out when connecting. */
  private learn<R extends { type: 'success' } | { type: 'error'; error: string }>(
    feature: keyof PrivateNetworkSupport,
    result: R,
  ): R {
    const support: Support | undefined =
      result.type === 'success'
        ? 'supported'
        : result.error === 'unsupported'
          ? 'unsupported'
          : undefined;
    if (support !== undefined && support !== this.stateValue.support[feature]) {
      this.update({ support: { ...this.stateValue.support, [feature]: support } });
    }
    return result;
  }
}
