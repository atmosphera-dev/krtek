import { normalizeAddress } from '../../../../shared/private-networks/cidr';
import { LocalRule, SplitDnsPath } from '../../../../shared/private-networks/types';
import { Row } from './rows';
import {
  domainRowProblem,
  needsPathSelection,
  resolverProblem,
  rulesForResolver,
  selectedLocalRuleId,
  SplitDnsDraft,
} from './split-dns-draft';
import { SplitDnsTunnel, usesLocal, usesTunnel } from './split-dns-policy';
import {
  domainHelp,
  problemText,
  ruleLabel,
  splitDnsPathHelp,
  splitDnsPathText,
} from './texts';

/** What the split DNS fields show, for its own editor and for the review of an import. */
export function splitDnsFields(
  draft: SplitDnsDraft,
  rules: LocalRule[],
  tunnel: SplitDnsTunnel | undefined,
  paths: SplitDnsPath[],
) {
  const resolver = normalizeAddress(draft.resolver);
  const selectedRuleId = selectedLocalRuleId(draft, rules);
  const selectedRule = rules.find((rule) => rule.id === selectedRuleId);
  const matching = rulesForResolver(rules, resolver);
  const problem = resolverProblem(draft, tunnel);
  const tunnelIsMissing = tunnel === undefined || tunnel.id !== draft.tunnelId;

  return {
    domains: draft.domains.map((row) => domainField(draft, row)),
    resolverProblemText: problem && problemText(problem),
    paths: paths.map((path) => ({
      path,
      text: splitDnsPathText(path),
      help: splitDnsPathHelp(path, selectedRule),
    })),
    /** Missing when the stored choice can't be used and the user has to choose again. */
    selectedPath: needsPathSelection(draft, tunnel) ? undefined : draft.path,
    pathHelp: splitDnsPathHelp(draft.path, selectedRule),
    pathProblemText:
      usesTunnel(draft.path) && tunnelIsMissing ? problemText('missing-tunnel') : undefined,
    tunnelIsOff: usesTunnel(draft.path) && !tunnelIsMissing && !tunnel.enabled,
    /** Whether the "Local network" choice applies to the chosen path. */
    showRules: usesLocal(draft.path),
    canChooseRule: resolver !== undefined && matching.length > 0,
    rules: matching.map((rule) => ({ id: rule.id, text: ruleLabel(rule) })),
    selectedRuleId: matching.some((rule) => rule.id === selectedRuleId)
      ? selectedRuleId
      : undefined,
    ruleIsOff: selectedRule?.enabled === false,
    ruleProblemText:
      resolver !== undefined && matching.length === 0
        ? problemText('resolver-not-covered')
        : undefined,
  };
}

function domainField(draft: SplitDnsDraft, row: Row) {
  const problem = domainRowProblem(draft, row);
  return {
    row,
    problemText: problem && problemText(problem),
    help: domainHelp(row.text),
  };
}
