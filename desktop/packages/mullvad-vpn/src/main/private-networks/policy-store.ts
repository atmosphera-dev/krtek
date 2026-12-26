import * as grpcTypes from 'management-interface/management-interface/grpc-types';

import { LocalNetworkAccess } from '../../shared/private-networks/types';
import { convertToLocalNetworkAccess, policySnapshot } from './grpc-conversions';

/**
 * Holds the exact settings last read from the daemon. They are what a change is compared with, and
 * they stay in the main process.
 */
export class PolicyStore {
  private stored?: { snapshot: string; policy: grpcTypes.LocalNetworkAccess };

  public remember(settings: grpcTypes.Settings) {
    const policy = settings.getLocalNetworkAccess() ?? new grpcTypes.LocalNetworkAccess();
    this.stored = { snapshot: policySnapshot(policy), policy };
  }

  /** The exact stored settings, if `snapshot` still names them. */
  public expected(snapshot: string): grpcTypes.LocalNetworkAccess | undefined {
    return this.stored?.snapshot === snapshot ? this.stored.policy : undefined;
  }

  /** The compare-and-set request for a change, or undefined if the settings have moved on. */
  public update(policy: LocalNetworkAccess): grpcTypes.LocalNetworkPolicyUpdate | undefined {
    const expected = this.expected(policy.snapshot);
    if (expected === undefined) {
      return undefined;
    }
    const update = new grpcTypes.LocalNetworkPolicyUpdate();
    update.setPolicy(convertToLocalNetworkAccess(expected, policy));
    update.setExpected(expected);
    return update;
  }
}
