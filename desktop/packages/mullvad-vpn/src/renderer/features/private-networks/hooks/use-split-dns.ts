import { useCallback } from 'react';

import { useSelector } from '../../../redux/store';
import {
  hasSplitDnsConnection,
  hasSplitDnsSettings,
  splitDnsNeedsAttention,
  tunnelOf,
} from '../utils/policy';
import { prepareSwitch } from '../utils/prepared-change';
import {
  domainText,
  effectivePath,
  splitDnsPolicyProblem,
  usesLocal,
} from '../utils/split-dns-policy';
import {
  problemText,
  ruleLabel,
  splitDnsPathText,
  splitDnsRepairText,
  splitDnsRowText,
  splitDnsStateText,
  splitDnsUsedOnText,
} from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { usePolicyChange } from './use-policy-change';

/** The split DNS page while its editor is closed. */
export function useSplitDns() {
  const { condition, conditionText, policy } = useLocalNetworkAccess();
  const localNetworkStatus = useSelector((state) => state.privateNetworks.localNetworkStatus);
  const { splitDns: splitDnsState, blockedDns } = localNetworkStatus ?? {};
  const { saving, problem, save } = usePolicyChange();

  /** `needs-editor` means nothing was saved: open the editor with `turnOn`. */
  const setEnabled = useCallback(
    async (enabled: boolean): Promise<'saved' | 'failed' | 'needs-editor'> => {
      if (!policy) {
        return 'failed';
      }
      const splitDns = { ...policy.splitDns, enabled };
      if (enabled && splitDnsPolicyProblem(splitDns, policy.rules, policy.tunnels)) {
        return 'needs-editor';
      }
      const saved = await save(prepareSwitch(policy, (policy) => ({ ...policy, splitDns })));
      return saved ? 'saved' : 'failed';
    },
    [policy, save],
  );

  const needsRepair = condition === 'split-dns-invalid';
  const splitDns = policy?.splitDns;
  const path = splitDns && effectivePath(splitDns);
  const rule =
    path && usesLocal(path)
      ? policy?.rules.find((rule) => rule.id === splitDns?.localRuleId)
      : undefined;

  return {
    condition,
    conditionText: needsRepair ? splitDnsRepairText() : conditionText,
    policy,
    /** Show "Set up a connection". */
    needsConnection: policy !== undefined && !hasSplitDnsConnection(policy),
    /** Nothing is stored yet, so the page opens with the editor. */
    needsSetup:
      condition === 'ready' &&
      policy !== undefined &&
      hasSplitDnsConnection(policy) &&
      !hasSplitDnsSettings(policy),
    /** The stored settings are wrong, and only the editor can repair them. */
    needsRepair,
    enabled: splitDns?.enabled ?? false,
    canChange: condition === 'ready' && !saving,
    saving,
    errorText: problem && problemText(problem),
    /** What the daemon says about it, unless it simply works. */
    stateText: splitDnsStateText(splitDnsState, blockedDns),
    needsAttention: splitDnsNeedsAttention(condition, splitDnsState, blockedDns),
    rowText: splitDnsRowText(condition, splitDns?.enabled ?? false, splitDnsState, blockedDns),
    domains: splitDns?.suffixes.map(domainText) ?? [],
    resolver: splitDns?.resolver,
    pathText: path && splitDnsPathText(path),
    ruleText: rule && ruleLabel(rule),
    usedOnText: rule && splitDns?.enabled ? splitDnsUsedOnText(rule) : undefined,
    tunnel: policy && tunnelOf(policy),
    setEnabled,
  };
}
