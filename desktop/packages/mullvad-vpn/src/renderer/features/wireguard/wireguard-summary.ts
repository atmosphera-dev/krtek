import { WireGuardCarrierState } from '../home/utils';

// What the main screen needs to know about WireGuard. The data comes from the daemon once its store
// slice exists; until then `WireGuardProvider` is the only source.
export interface WireGuardSummary {
  // Undefined when no tunnel is saved.
  tunnel?: {
    enabled: boolean;
    routedRanges: string[];
  };
  carrier?: WireGuardCarrierState;
  // The network that WireGuard is paused on, ready to be shown.
  pausedOn?: string;
  // True while a change is being saved.
  saving?: boolean;
}

export const noWireGuard: WireGuardSummary = {};
