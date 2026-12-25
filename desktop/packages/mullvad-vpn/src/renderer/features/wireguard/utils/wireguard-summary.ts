import {
  WireGuardState,
  WireGuardStatus,
  WireGuardTunnel,
} from '../../../../shared/private-networks/types';
import { pausedText } from '../../private-networks/utils/texts';

/** What the main screen needs to know about WireGuard. */
export interface WireGuardSummary {
  /** Missing when no tunnel is saved. */
  tunnel?: {
    enabled: boolean;
    routedRanges: string[];
  };
  carrier?: WireGuardState['type'];
  /** "Paused on Burrow". Only while it is paused. */
  pausedText?: string;
}

export function getWireGuardSummary(
  tunnel: WireGuardTunnel | undefined,
  status: WireGuardStatus | undefined,
): WireGuardSummary {
  const state = status?.state;
  return {
    tunnel: tunnel && { enabled: tunnel.enabled, routedRanges: tunnel.routedPrefixes },
    carrier: state?.type,
    pausedText: state?.type === 'paused' ? pausedText(state.reason, status?.network) : undefined,
  };
}
