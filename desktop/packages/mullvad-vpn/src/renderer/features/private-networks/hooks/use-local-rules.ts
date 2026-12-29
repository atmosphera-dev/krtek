import { useCallback } from 'react';

import { LocalRule } from '../../../../shared/private-networks/types';
import { useSelector } from '../../../redux/store';
import { canChangePolicy, canOnlyBeDeleted, hasTwin, storedRuleProblem } from '../utils/policy';
import { prepareRuleDeletion, prepareSwitch } from '../utils/prepared-change';
import {
  damagedRuleText,
  enableRulesText,
  forwardingText,
  localGuardText,
  problemText,
  ruleName,
  ruleNetworkText,
  ruleStateText,
} from '../utils/texts';
import { useLocalNetworkAccess } from './use-local-network-access';
import { usePolicyChange } from './use-policy-change';

/** The local network rules on the "Local network sharing" page. */
export function useLocalRules() {
  const { condition, conditionText, policy } = useLocalNetworkAccess();
  const status = useSelector((state) => state.privateNetworks.localNetworkStatus);
  const { saving, problem, save, clearProblem } = usePolicyChange();

  /** Turn rules on only after asking, with `enableText`. */
  const setEnabled = useCallback(
    async (enabled: boolean) =>
      policy
        ? save(policy, (policy) => prepareSwitch(policy, (policy) => ({ ...policy, enabled })))
        : false,
    [policy, save],
  );
  const setSkipForExcludedApps = useCallback(
    async (skipLocalRulesForExcludedApps: boolean) =>
      policy
        ? save(policy, (policy) =>
            prepareSwitch(policy, (policy) => ({ ...policy, skipLocalRulesForExcludedApps })),
          )
        : false,
    [policy, save],
  );
  /**
   * Call with the rule that the question to the user was about, and whether another one had its ID
   * then. If it resolves to false, keep the question open and show `errorText` in it.
   */
  const deleteRule = useCallback(
    async (rule: LocalRule, hadTwin: boolean) =>
      policy ? save(policy, (policy) => prepareRuleDeletion(policy, rule, hadTwin)) : false,
    [policy, save],
  );

  return {
    condition,
    conditionText,
    enabled: policy?.enabled ?? false,
    skipForExcludedApps: policy?.skipLocalRulesForExcludedApps ?? true,
    canChange: canChangePolicy(condition) && !saving,
    saving,
    errorText: problem && problemText(problem),
    forwardingText: policy && forwardingText(policy, status),
    /** Empty when there is nothing to say. Keep its lines reserved unless it is undefined. */
    guardText: localGuardText(status?.localGuard),
    isUnprotected: status?.unprotected !== undefined,
    enableText: enableRulesText(status),
    rules: (policy?.rules ?? []).map((rule, index, rules) => ({
      rule,
      name: ruleName(rule),
      rangesText: rule.cidrs.join(', '),
      networkText: ruleNetworkText(rule),
      hasTwin: hasTwin(rules, rule),
      canEdit: !canOnlyBeDeleted(rules, index),
      stateText: storedRuleProblem(rules, index)
        ? damagedRuleText(canOnlyBeDeleted(rules, index))
        : ruleStateText(status?.rules.find(({ id }) => id === rule.id)?.state),
    })),
    setEnabled,
    setSkipForExcludedApps,
    deleteRule,
    clearError: clearProblem,
  };
}
