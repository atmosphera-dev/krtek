import { useCallback, useState } from 'react';

import { DeleteTunnelError, WireGuardTunnel } from '../../../../shared/private-networks/types';
import { useAppContext } from '../../../context';
import { useSelector } from '../../../redux/store';
import { makeChange } from '../utils/make-change';
import { canChangePolicy, canSwitchTunnel, TunnelChange, tunnelOf } from '../utils/policy';
import { prepareTunnelDeletion, prepareTunnelSwitch } from '../utils/prepared-change';
import { isTunnelDamaged } from '../utils/ranges';
import {
  blockedRangesText,
  conditionsRow,
  damagedTunnelText,
  deleteTunnelErrorText,
  problemText,
  splitDnsRowText,
  tunnelScopeText,
  wireGuardStatusText,
} from '../utils/texts';
import { useKeepPage } from './use-keep-page';
import { useLocalNetworkAccess } from './use-local-network-access';
import { useNow } from './use-now';
import { useObservesNetworks } from './use-observes-networks';
import { usePolicyChange } from './use-policy-change';
import { useRangesUnprotected } from './use-ranges-unprotected';

/** The WireGuard rows of the main window and of Settings, and the WireGuard page. */
export function useWireGuardTunnel() {
  const { privateNetworks } = useAppContext();
  const { condition, conditionText, policy } = useLocalNetworkAccess();
  const status = useSelector((state) => state.privateNetworks.wireGuardStatus);
  const localNetworkStatus = useSelector((state) => state.privateNetworks.localNetworkStatus);
  const { splitDns: splitDnsState, blockedDns } = localNetworkStatus ?? {};
  const observesNetworks = useObservesNetworks();
  const isUnprotected = useRangesUnprotected();
  const support = useSelector((state) => state.privateNetworks.support);
  const { saving, problem, save, clearProblem } = usePolicyChange();
  const [deleting, setDeleting] = useState(false);
  useKeepPage(deleting);
  const [deleteError, setDeleteError] = useState<DeleteTunnelError | 'service-away'>();
  const now = useNow(status?.state.type === 'connected');

  const tunnel = policy && tunnelOf(policy);
  const busy = saving || deleting;
  const canChange = canChangePolicy(condition) && tunnel !== undefined && !busy;

  const change = useCallback(
    async (tunnelChange: TunnelChange) => {
      setDeleteError(undefined);
      return policy && tunnel
        ? save(policy, (policy) => prepareTunnelSwitch(policy, tunnel, tunnelChange))
        : false;
    },
    [policy, tunnel, save],
  );
  const setEnabled = useCallback((enabled: boolean) => change({ enabled }), [change]);
  const setRouteThroughMullvad = useCallback(
    (routeThroughMullvad: boolean) => change({ routeThroughMullvad }),
    [change],
  );

  /**
   * Call with the tunnel that the user confirmed to delete. Resolves to true once it is gone. The
   * daemon deletes keys that are left behind when it starts again.
   */
  const deleteTunnel = useCallback(
    async (confirmed: WireGuardTunnel): Promise<boolean> => {
      if (!policy) {
        return false;
      }
      clearProblem();
      setDeleteError(undefined);
      setDeleting(true);
      try {
        const outcome = await makeChange(
          policy,
          (policy) => prepareTunnelDeletion(policy, confirmed),
          ({ snapshot }) => privateNetworks.deleteTunnel(snapshot),
          (change) => privateNetworks.readPolicy(change),
        );
        if (outcome.type === 'problem') {
          setDeleteError(outcome.problem);
        } else if (outcome.type === 'error') {
          setDeleteError(outcome.away ? 'service-away' : outcome.error);
        }
        return outcome.type === 'success';
      } catch {
        setDeleteError('failed');
        return false;
      } finally {
        setDeleting(false);
      }
    },
    [policy, privateNetworks, clearProblem],
  );

  return {
    condition,
    conditionText,
    policy,
    /** Missing means that a tunnel can be added, once `condition` is no longer `loading`. */
    tunnel,
    status,
    statusText:
      tunnel &&
      (tunnel.enabled && isTunnelDamaged(tunnel, policy)
        ? damagedTunnelText()
        : wireGuardStatusText(tunnel, status, now, observesNetworks, isUnprotected)),
    isUnprotected,
    scopeText: tunnelScopeText(isUnprotected),
    /** Some of the ranges are only blocked, whatever the tunnel does. */
    blockedRangesText: tunnel && blockedRangesText(tunnel.routedPrefixes, tunnel.peerAllowedIps),
    conditionsRow: tunnel && conditionsRow(tunnel, status),
    splitDnsText: splitDnsRowText(
      condition,
      policy?.splitDns.enabled ?? false,
      splitDnsState,
      blockedDns,
    ),
    canChange,
    /** Whether `setEnabled` can do something. */
    canSwitch: canChange && canSwitchTunnel(tunnel, status?.state),
    busy,
    /** There is another tunnel now, so the question about deleting has to be asked again. */
    mustAskAgain: deleteError === 'conflict',
    errorText: deleteError ? deleteTunnelErrorText(deleteError) : problem && problemText(problem),
    /** `unsupported` is normal for now: dim the button and show `unsupportedText`. */
    importSupport: support.importTunnel,
    deleteSupport: support.deleteTunnel,
    unsupportedText: problemText('unsupported'),
    setEnabled,
    setRouteThroughMullvad,
    deleteTunnel,
  };
}
