import { useSelector } from '../../../redux/store';
import { policyCondition } from '../utils/policy';
import { policyConditionText } from '../utils/texts';

/** The stored settings, and whether they can be shown and changed. */
export function useLocalNetworkAccess() {
  const reading = useSelector((state) => state.privateNetworks.policy);
  const condition = policyCondition(reading);

  return {
    condition,
    conditionText: policyConditionText(condition),
    policy: reading === 'unreadable' ? undefined : reading,
  };
}
