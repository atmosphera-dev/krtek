import { normalizeAddress } from '../../../shared/private-networks/cidr';
import { LocalRule } from '../../../shared/private-networks/types';
import {
  rulesForResolver,
  selectedLocalRuleId,
  SplitDnsDraft,
} from '../../features/private-networks/utils/split-dns-draft';
import { usesLocal } from '../../features/private-networks/utils/split-dns-policy';

export type LocalRuleNote = 'needs-resolver' | 'not-covered' | 'selected-not-covered' | 'rule-off';

/** What there is to say about the local network that split DNS uses, if anything. */
export function localRuleNote(draft: SplitDnsDraft, rules: LocalRule[]): LocalRuleNote | undefined {
  if (!usesLocal(draft.path)) {
    return undefined;
  }
  const resolver = normalizeAddress(draft.resolver);
  const matching = rulesForResolver(rules, resolver);
  const selectedId = selectedLocalRuleId(draft, rules);
  const selected = matching.find((rule) => rule.id === selectedId);
  if (matching.length === 0) {
    return resolver === undefined ? 'needs-resolver' : 'not-covered';
  } else if (resolver !== undefined && selectedId !== undefined && selected === undefined) {
    return 'selected-not-covered';
  }
  return selected?.enabled === false ? 'rule-off' : undefined;
}
