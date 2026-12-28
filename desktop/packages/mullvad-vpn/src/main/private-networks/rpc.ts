import type * as grpcTypes from 'management-interface/management-interface/grpc-types';

import {
  DeleteTunnelResult,
  DnsCheckResult,
  ImportConfirmation,
  ImportConfirmResult,
  ImportPreviewResult,
  LocalNetworkAccess,
  LocalNetworkAccessReading,
  LocalNetworkStatus,
  ManualTunnelInput,
  PolicyChangeResult,
  PrivateNetworkSupport,
  ToolRouteResult,
  WireGuardStatus,
} from '../../shared/private-networks/types';

/**
 * The daemon calls behind this feature. Calls that return a result never reject, so that nothing
 * the daemon says about a request can end up in a log or an error dialog.
 */
export interface PrivateNetworksRpc {
  getWireGuardStatus(): Promise<WireGuardStatus | undefined>;
  getLocalNetworkStatus(): Promise<LocalNetworkStatus>;
  getSupport(): Promise<PrivateNetworkSupport>;
  getLocalNetworkAccess(): Promise<LocalNetworkAccessReading>;
  setLocalNetworkAccess(policy: LocalNetworkAccess): Promise<PolicyChangeResult>;
  deleteTunnel(snapshot: string): Promise<DeleteTunnelResult>;
  previewImport(request: grpcTypes.HomeImportRequest): Promise<ImportPreviewResult>;
  previewManualImport(input: ManualTunnelInput): Promise<ImportPreviewResult>;
  confirmImport(confirmation: ImportConfirmation): Promise<ImportConfirmResult>;
  cancelImport(draftId: string): Promise<void>;
  inspectPingRoute(address: string): Promise<ToolRouteResult>;
  runDnsCheck(domain: string): Promise<DnsCheckResult>;
}
