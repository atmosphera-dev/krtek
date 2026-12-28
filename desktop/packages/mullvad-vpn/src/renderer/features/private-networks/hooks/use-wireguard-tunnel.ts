import { useCallback, useState } from 'react';

import { DeleteTunnelError } from '../../../../shared/private-networks/types';
import { useAppContext } from '../../../context';
import { useSelector } from '../../../redux/store';
import { canSwitchTunnel, TunnelChange, tunnelOf } from '../utils/policy';
import { prepareTunnelSwitch } from '../utils/prepared-change';
import {
  blockedRangesText,
  conditionsRow,
  deleteTunnelErrorText,
  problemText,
  splitDnsRowText,
  tunnelScopeText,
  wireGuardStatusText,
} from '../utils/texts';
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
  const [deleteError, setDeleteError] = useState<DeleteTunnelError>();
  const now = useNow(status?.state.type === 'connected');

  const tunnel = policy && tunnelOf(policy);
  const busy = saving || deleting;
  const canChange = condition === 'ready' && tunnel !== undefined && !busy;

  const change = useCallback(
    async (tunnelChange: TunnelChange) => {
      setDeleteError(undefined);
      return policy ? save(prepareTunnelSwitch(policy, tunnelChange)) : false;
    },
    [policy, save],
  );
  const setEnabled = useCallback((enabled: boolean) => change({ enabled }), [change]);
  const setRouteThroughMullvad = useCallback(
    (routeThroughMullvad: boolean) => change({ routeThroughMullvad }),
    [change],
  );

  /** Call after the user has confirmed. Resolves to true once the tunnel and its keys are gone. */
  const deleteTunnel = useCallback(async (): Promise<boolean> => {
    if (!policy) {
      return false;
    }
    clearProblem();
    setDeleteError(undefined);
    setDeleting(true);
    try {
      const result = await privateNetworks.deleteTunnel(policy.snapshot);
      setDeleteError(result.type === 'error' ? result.error : undefined);
      return result.type === 'success';
    } catch {
      setDeleteError('failed');
      return false;
    } finally {
      setDeleting(false);
    }
  }, [policy, privateNetworks, clearProblem]);

  return {
    condition,
    conditionText,
    policy,
    /** Missing means that a tunnel can be added, once `condition` is no longer `loading`. */
    tunnel,
    status,
    statusText: tunnel && wireGuardStatusText(tunnel, status, now, observesNetworks, isUnprotected),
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
