import { normalizeAddress } from '../../../../shared/private-networks/cidr';
import {
  ImportPreview,
  LocalNetworkAccess,
  LocalRule,
  SplitDnsPath,
  SplitDnsPolicy,
} from '../../../../shared/private-networks/types';
import { policyProblem, tunnelOf } from './policy';
import { createRow, Row, rowTexts } from './rows';
import { sameValue } from './same-value';
import {
  canReachThrough,
  domainText,
  normalizeDomain,
  ruleCovers,
  SplitDnsTunnel,
  usesLocal,
  usesTunnel,
} from './split-dns-policy';

export interface SplitDnsDraft {
  enabled: boolean;
  domains: Row[];
  resolver: string;
  path: SplitDnsPath;
  localRuleId?: string;
  tunnelId?: string;
  /** False keeps the format of old settings, for a daemon that knows no other. */
  explicitPath: boolean;
  /** The user picked the rule, so it isn't replaced by one that fits the server better. */
  explicitLocalRule: boolean;
  /** The server came from the WireGuard profile and wasn't changed. */
  importedResolver: boolean;
  /** Stored settings name a tunnel although they don't use it. */
  strayTunnel: boolean;
}

export type SplitDnsProblem =
  | 'invalid-domain'
  | 'duplicate-domain'
  | 'missing-domain'
  | 'invalid-resolver'
  | 'conflicting-paths'
  | 'missing-tunnel'
  | 'tunnel-cannot-reach-resolver'
  | 'missing-local-rule'
  | 'resolver-not-covered';

export function splitDnsDraftFrom(splitDns: SplitDnsPolicy): SplitDnsDraft {
  return {
    enabled: splitDns.enabled,
    domains: splitDns.suffixes.map((suffix) => createRow(domainText(suffix))),
    resolver: splitDns.resolver ?? '',
    path: splitDns.path ?? (splitDns.tunnel === undefined ? 'local' : 'tunnel'),
    localRuleId: splitDns.localRuleId,
    tunnelId: splitDns.tunnel?.id,
    explicitPath: splitDns.path !== undefined,
    explicitLocalRule: splitDns.localRuleId !== undefined,
    importedResolver: false,
    strayTunnel: splitDns.path === 'local' && splitDns.tunnel !== undefined,
  };
}

export function previewedTunnel(preview: ImportPreview): SplitDnsTunnel {
  return { ...preview, id: preview.draftId, enabled: false };
}

/** The choices in the connection list. An import is about its tunnel, so it can't be left out. */
export function splitDnsPaths(
  hasTunnel: boolean,
  hasLocalRule: boolean,
  importing = false,
): SplitDnsPath[] {
  const paths: Array<[SplitDnsPath, boolean]> = [
    ['automatic', hasTunnel && hasLocalRule],
    ['tunnel', hasTunnel],
    ['local', hasLocalRule && !importing],
  ];
  return paths.filter(([, available]) => available).map(([path]) => path);
}

export function selectPath(
  draft: SplitDnsDraft,
  path: SplitDnsPath,
  tunnelId: string | undefined,
  explicitPath: boolean,
): SplitDnsDraft {
  return {
    ...draft,
    path,
    explicitPath,
    tunnelId: usesTunnel(path) ? tunnelId : undefined,
    localRuleId: usesLocal(path) ? draft.localRuleId : undefined,
    explicitLocalRule: draft.explicitLocalRule && usesLocal(path),
    strayTunnel: false,
  };
}

/** The stored choice no longer works, so none of the choices is shown as selected. */
export function needsPathSelection(draft: SplitDnsDraft, tunnel?: SplitDnsTunnel): boolean {
  return (
    draft.strayTunnel ||
    (!usesLocal(draft.path) && draft.localRuleId !== undefined) ||
    (usesTunnel(draft.path) && (tunnel === undefined || tunnel.id !== draft.tunnelId))
  );
}

export function rulesForResolver(rules: LocalRule[], resolver?: string): LocalRule[] {
  if (resolver === undefined) {
    return rules.length === 1 ? rules : [];
  }
  return rules.filter((rule) => ruleCovers(rule, resolver));
}

export function selectedLocalRuleId(draft: SplitDnsDraft, rules: LocalRule[]): string | undefined {
  if (!usesLocal(draft.path) || draft.explicitLocalRule) {
    return draft.localRuleId;
  }
  const matching = rulesForResolver(rules, normalizeAddress(draft.resolver));
  if (matching.some((rule) => rule.id === draft.localRuleId)) {
    return draft.localRuleId;
  }
  return matching.length === 1 ? matching[0].id : undefined;
}

export function domainRowProblem(
  draft: SplitDnsDraft,
  row: Row,
): 'invalid-domain' | 'duplicate-domain' | undefined {
  if (row.text === '') {
    return undefined;
  }
  const domain = normalizeDomain(row.text);
  if (domain === undefined) {
    return 'invalid-domain';
  }
  const isDuplicate = draft.domains.some(
    (other) => other.id !== row.id && normalizeDomain(other.text) === domain,
  );
  return isDuplicate ? 'duplicate-domain' : undefined;
}

export function resolverProblem(
  draft: SplitDnsDraft,
  tunnel?: SplitDnsTunnel,
): 'invalid-resolver' | 'tunnel-cannot-reach-resolver' | undefined {
  const resolver = normalizeAddress(draft.resolver);
  if (resolver === undefined) {
    return draft.resolver === '' ? undefined : 'invalid-resolver';
  }
  const unreachable = usesTunnel(draft.path) && tunnel && !canReachThrough(tunnel, resolver);
  return unreachable ? 'tunnel-cannot-reach-resolver' : undefined;
}

/** The first thing to correct, in the order of the fields on the screen. */
export function splitDnsProblem(
  draft: SplitDnsDraft,
  rules: LocalRule[],
  tunnel?: SplitDnsTunnel,
): SplitDnsProblem | undefined {
  const resolver = normalizeAddress(draft.resolver);
  const domains = rowTexts(draft.domains).map(normalizeDomain);
  if (domains.includes(undefined)) {
    return 'invalid-domain';
  } else if (new Set(domains).size !== domains.length) {
    return 'duplicate-domain';
  } else if (draft.resolver !== '' && resolver === undefined) {
    return 'invalid-resolver';
  } else if (!draft.enabled) {
    return undefined;
  } else if (domains.length === 0) {
    return 'missing-domain';
  } else if (resolver === undefined) {
    return 'invalid-resolver';
  }
  return pathProblem(draft, rules, tunnel, resolver);
}

function pathProblem(
  draft: SplitDnsDraft,
  rules: LocalRule[],
  tunnel: SplitDnsTunnel | undefined,
  resolver: string,
): SplitDnsProblem | undefined {
  const selected = selectedLocalRuleId(draft, rules);
  if (draft.strayTunnel || (!usesLocal(draft.path) && selected !== undefined)) {
    return 'conflicting-paths';
  }
  if (usesTunnel(draft.path)) {
    if (tunnel === undefined || tunnel.id !== draft.tunnelId) {
      return 'missing-tunnel';
    } else if (!canReachThrough(tunnel, resolver)) {
      return 'tunnel-cannot-reach-resolver';
    }
  }
  if (usesLocal(draft.path)) {
    const matching = rulesForResolver(rules, resolver);
    if (matching.length > 0 && selected === undefined) {
      return 'missing-local-rule';
    } else if (!matching.some((rule) => rule.id === selected)) {
      return 'resolver-not-covered';
    }
  }
  return undefined;
}

function splitDnsInput(
  draft: SplitDnsDraft,
  rules: LocalRule[],
  tunnel: SplitDnsPolicy['tunnel'],
): SplitDnsPolicy {
  return {
    enabled: draft.enabled,
    suffixes: rowTexts(draft.domains)
      .map(normalizeDomain)
      .filter((domain) => domain !== undefined),
    resolver: normalizeAddress(draft.resolver),
    localRuleId: selectedLocalRuleId(draft, rules),
    tunnel,
    path: draft.explicitPath ? draft.path : undefined,
  };
}

/**
 * The settings with only split DNS replaced, or undefined if something has to be corrected. `policy`
 * can have a rule that is not in `saved` yet.
 */
export function withSplitDns(
  policy: LocalNetworkAccess,
  draft: SplitDnsDraft,
  saved = policy,
): LocalNetworkAccess | undefined {
  if (splitDnsProblem(draft, policy.rules, tunnelOf(policy)) !== undefined) {
    return undefined;
  }
  const tunnel = usesTunnel(draft.path) || draft.strayTunnel ? { id: draft.tunnelId } : undefined;
  const changed = { ...policy, splitDns: splitDnsInput(draft, policy.rules, tunnel) };
  return policyProblem(changed, saved) === undefined ? changed : undefined;
}

/** Split DNS to save together with an import. The daemon fills in the new tunnel's ID. */
export function splitDnsForImport(
  draft: SplitDnsDraft,
  rules: LocalRule[],
  preview: ImportPreview,
): SplitDnsPolicy | undefined {
  const isComplete =
    draft.enabled &&
    usesTunnel(draft.path) &&
    splitDnsProblem(draft, rules, previewedTunnel(preview)) === undefined;
  return isComplete ? splitDnsInput(draft, rules, {}) : undefined;
}

/** The IDs of rows, and empty rows, don't make a draft different. */
export function sameSplitDnsDraft(a: SplitDnsDraft, b: SplitDnsDraft): boolean {
  const content = (draft: SplitDnsDraft) => ({
    ...draft,
    domains: rowTexts(draft.domains),
    importedResolver: false,
  });
  return sameValue(content(a), content(b));
}

/** What a first setup starts with, preferring a server that every path can reach. */
export function initialSplitDnsDraft(
  policy: LocalNetworkAccess,
  tunnel: SplitDnsTunnel | undefined = tunnelOf(policy),
): SplitDnsDraft {
  const hasRules = policy.rules.length > 0;
  const path = tunnel === undefined ? 'local' : hasRules ? 'automatic' : 'tunnel';
  const resolvers = (tunnel?.dnsServers ?? [])
    .map(normalizeAddress)
    .filter((server) => server !== undefined)
    .filter((server) => tunnel !== undefined && canReachThrough(tunnel, server));
  const resolver =
    resolvers.find(
      (server) => path === 'automatic' && rulesForResolver(policy.rules, server).length > 0,
    ) ?? resolvers[0];
  const matching = usesLocal(path) ? rulesForResolver(policy.rules, resolver) : [];
  return {
    enabled: tunnel !== undefined || hasRules,
    domains: [],
    resolver: resolver ?? '',
    path,
    localRuleId: matching.length === 1 ? matching[0].id : undefined,
    tunnelId: tunnel?.id,
    explicitPath: policy.supportsSplitDnsPaths || path === 'automatic',
    explicitLocalRule: false,
    importedResolver: resolver !== undefined,
    strayTunnel: false,
  };
}
