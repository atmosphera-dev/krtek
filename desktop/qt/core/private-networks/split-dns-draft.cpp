// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/split-dns-draft.h"

#include "private-networks/domain-name.h"
#include "private-networks/ip-range.h"
#include "private-networks/policy-rules.h"

#include <QSet>

#include <algorithm>

namespace krtek::networks {
namespace {

SplitDnsDraft content(SplitDnsDraft draft) {
    draft.domains = filledTexts(draft.domains);
    draft.importedResolver = false;
    return draft;
}

SplitDnsDraft meaning(const SplitDnsDraft &draft) {
    SplitDnsDraft normal = content(draft);
    for (QString &domain : normal.domains)
        domain = normalizeDomain(domain).value_or(domain);
    normal.domains.removeDuplicates();
    return normal;
}

bool hasRule(const QList<LocalRule> &rules, const std::optional<QString> &id) {
    return std::ranges::any_of(rules,
                               [&id](const LocalRule &rule) { return id && rule.id == *id; });
}

MaybeProblem pathProblem(const SplitDnsDraft &draft, const QList<LocalRule> &rules,
                         const std::optional<DnsTunnel> &tunnel, const QString &resolver) {
    const auto selected = selectedLocalRuleId(draft, rules);
    if (draft.strayTunnel || (!usesLocal(draft.path) && selected))
        return EditorProblem::ConflictingPaths;
    if (usesTunnel(draft.path)) {
        if (!tunnel || tunnel->id != draft.tunnelId)
            return EditorProblem::MissingTunnel;
        if (!canReachThrough(*tunnel, resolver))
            return EditorProblem::TunnelCannotReachResolver;
    }
    if (usesLocal(draft.path)) {
        const auto matching = rulesForResolver(rules, resolver);
        if (!matching.isEmpty() && !selected)
            return EditorProblem::MissingLocalRule;
        if (!hasRule(matching, selected))
            return EditorProblem::ResolverNotCovered;
    }
    return {};
}

SplitDns splitDnsOf(const SplitDnsDraft &draft, const QList<LocalRule> &rules,
                    const std::optional<SplitDns::Tunnel> &tunnel) {
    SplitDns splitDns{.enabled = draft.enabled,
                      .resolver = normalizeAddress(draft.resolver),
                      .localRuleId = selectedLocalRuleId(draft, rules),
                      .tunnel = tunnel};
    for (const QString &text : filledTexts(draft.domains))
        splitDns.suffixes << normalizeDomain(text).value_or(text);
    if (draft.explicitPath)
        splitDns.path = draft.path;
    return splitDns;
}

// The servers of the profile that the tunnel can reach.
QStringList reachableServers(const DnsTunnel &tunnel) {
    QStringList servers;
    for (const QString &text : tunnel.dnsServers) {
        const auto server = normalizeAddress(text);
        if (server && canReachThrough(tunnel, *server))
            servers << *server;
    }
    return servers;
}

} // namespace

SplitDnsDraft splitDnsDraft(const SplitDns &splitDns) {
    SplitDnsDraft draft{
        .enabled = splitDns.enabled,
        .resolver = splitDns.resolver.value_or(QString()),
        .path =
            splitDns.path.value_or(splitDns.tunnel ? SplitDnsPath::Tunnel : SplitDnsPath::Local),
        .localRuleId = splitDns.localRuleId,
        .tunnelId = splitDns.tunnel ? splitDns.tunnel->id : std::nullopt,
        .explicitPath = splitDns.path.has_value(),
        .explicitLocalRule = splitDns.localRuleId.has_value(),
        .strayTunnel = splitDns.path == SplitDnsPath::Local && splitDns.tunnel,
    };
    for (const QString &suffix : splitDns.suffixes)
        draft.domains << domainText(suffix);
    return draft;
}

SplitDnsDraft initialSplitDnsDraft(const Policy &policy, const std::optional<DnsTunnel> &tunnel) {
    const bool hasRules = !policy.rules.isEmpty();
    SplitDnsDraft draft{.enabled = tunnel || hasRules};
    if (tunnel) {
        draft.path = hasRules ? SplitDnsPath::Automatic : SplitDnsPath::Tunnel;
        draft.tunnelId = tunnel->id;
        const auto servers = reachableServers(*tunnel);
        const auto isInRule = [&policy](const QString &server) {
            return !rulesForResolver(policy.rules, server).isEmpty();
        };
        const auto best = std::ranges::find_if(servers, isInRule);
        draft.resolver = best == servers.end() ? servers.value(0) : *best;
        draft.importedResolver = !servers.isEmpty();
    }
    draft.explicitPath = policy.supportsSplitDnsPaths || draft.path == SplitDnsPath::Automatic;
    if (usesLocal(draft.path)) {
        const auto matching = rulesForResolver(
            policy.rules, draft.importedResolver ? std::optional(draft.resolver) : std::nullopt);
        if (matching.size() == 1)
            draft.localRuleId = matching.first().id;
    }
    return draft;
}

bool sameSplitDnsDraft(const SplitDnsDraft &a, const SplitDnsDraft &b) {
    return content(a) == content(b);
}

bool sameSplitDnsMeaning(const SplitDnsDraft &a, const SplitDnsDraft &b) {
    return meaning(a) == meaning(b);
}

QList<SplitDnsPath> splitDnsPaths(bool hasTunnel, bool hasLocalRule, bool importing) {
    QList<SplitDnsPath> paths;
    if (hasTunnel && hasLocalRule)
        paths << SplitDnsPath::Automatic;
    if (hasTunnel)
        paths << SplitDnsPath::Tunnel;
    if (hasLocalRule && !importing)
        paths << SplitDnsPath::Local;
    return paths;
}

SplitDnsDraft withPath(SplitDnsDraft draft, SplitDnsPath path,
                       const std::optional<DnsTunnel> &tunnel, bool explicitPath) {
    draft.path = path;
    draft.explicitPath = explicitPath;
    draft.tunnelId = usesTunnel(path) && tunnel ? std::optional(tunnel->id) : std::nullopt;
    if (!usesLocal(path)) {
        draft.localRuleId.reset();
        draft.explicitLocalRule = false;
    }
    draft.strayTunnel = false;
    return draft;
}

SplitDnsDraft withResolver(SplitDnsDraft draft, const QString &resolver) {
    draft.resolver = resolver;
    draft.importedResolver = false;
    return draft;
}

SplitDnsDraft withLocalRule(SplitDnsDraft draft, const QString &ruleId) {
    draft.localRuleId = ruleId;
    draft.explicitLocalRule = true;
    return draft;
}

bool needsPathSelection(const SplitDnsDraft &draft, const std::optional<DnsTunnel> &tunnel) {
    return draft.strayTunnel || (!usesLocal(draft.path) && draft.localRuleId) ||
           (usesTunnel(draft.path) && (!tunnel || tunnel->id != draft.tunnelId));
}

QList<LocalRule> rulesForResolver(const QList<LocalRule> &rules,
                                  const std::optional<QString> &resolver) {
    if (!resolver)
        return rules.size() == 1 ? rules : QList<LocalRule>();
    QList<LocalRule> matching;
    for (const LocalRule &rule : rules) {
        if (ruleCovers(rule, *resolver))
            matching << rule;
    }
    return matching;
}

std::optional<QString> selectedLocalRuleId(const SplitDnsDraft &draft,
                                           const QList<LocalRule> &rules) {
    if (!usesLocal(draft.path) || draft.explicitLocalRule)
        return draft.localRuleId;
    const auto matching = rulesForResolver(rules, normalizeAddress(draft.resolver));
    if (hasRule(matching, draft.localRuleId))
        return draft.localRuleId;
    return matching.size() == 1 ? std::optional(matching.first().id) : std::nullopt;
}

MaybeProblem domainProblem(const SplitDnsDraft &draft, const QString &domain) {
    if (domain.isEmpty())
        return {};
    const auto normal = normalizeDomain(domain);
    if (!normal)
        return EditorProblem::InvalidDomain;
    const auto same = std::ranges::count_if(draft.domains, [&normal](const QString &other) {
        return normalizeDomain(other) == normal;
    });
    return same > 1 ? MaybeProblem(EditorProblem::DuplicateDomain) : std::nullopt;
}

MaybeProblem resolverProblem(const SplitDnsDraft &draft, const std::optional<DnsTunnel> &tunnel) {
    if (draft.resolver.isEmpty())
        return {};
    const auto resolver = normalizeAddress(draft.resolver);
    if (!resolver)
        return EditorProblem::InvalidResolver;
    const bool isUnreachable =
        usesTunnel(draft.path) && tunnel && !canReachThrough(*tunnel, *resolver);
    return isUnreachable ? MaybeProblem(EditorProblem::TunnelCannotReachResolver) : std::nullopt;
}

MaybeProblem splitDnsProblem(const SplitDnsDraft &draft, const QList<LocalRule> &rules,
                             const std::optional<DnsTunnel> &tunnel) {
    const auto resolver = normalizeAddress(draft.resolver);
    const QStringList texts = filledTexts(draft.domains);
    QSet<QString> domains;
    for (const QString &text : texts) {
        const auto domain = normalizeDomain(text);
        if (!domain)
            return EditorProblem::InvalidDomain;
        domains << *domain;
    }
    if (domains.size() != texts.size())
        return EditorProblem::DuplicateDomain;
    if (!draft.resolver.isEmpty() && !resolver)
        return EditorProblem::InvalidResolver;
    if (!draft.enabled)
        return {};
    if (domains.isEmpty())
        return EditorProblem::MissingDomain;
    if (!resolver)
        return EditorProblem::InvalidResolver;
    return pathProblem(draft, rules, tunnel, *resolver);
}

std::optional<Policy> withSplitDns(const Policy &policy, const SplitDnsDraft &draft,
                                   const Policy &saved) {
    const auto tunnel = tunnelOf(policy);
    if (splitDnsProblem(draft, policy.rules,
                        tunnel ? std::optional(dnsTunnel(*tunnel)) : std::nullopt))
        return {};
    std::optional<SplitDns::Tunnel> chosen;
    if (usesTunnel(draft.path) || draft.strayTunnel)
        chosen = SplitDns::Tunnel{.id = draft.tunnelId};
    Policy changed = policy;
    changed.splitDns = splitDnsOf(draft, policy.rules, chosen);
    return replacementFault(changed, saved) ? std::nullopt : std::optional(changed);
}

std::optional<SplitDns> splitDnsForImport(const SplitDnsDraft &draft, const QList<LocalRule> &rules,
                                          const ImportPreview &preview) {
    const bool isComplete = draft.enabled && usesTunnel(draft.path) &&
                            !splitDnsProblem(draft, rules, dnsTunnel(preview));
    return isComplete ? std::optional(splitDnsOf(draft, rules, SplitDns::Tunnel())) : std::nullopt;
}

LocalRuleNote localRuleNote(const SplitDnsDraft &draft, const QList<LocalRule> &rules) {
    if (!usesLocal(draft.path))
        return LocalRuleNote::None;
    const auto resolver = normalizeAddress(draft.resolver);
    const auto matching = rulesForResolver(rules, resolver);
    if (matching.isEmpty())
        return resolver ? LocalRuleNote::NotCovered : LocalRuleNote::NeedsResolver;
    const auto selectedId = selectedLocalRuleId(draft, rules);
    if (resolver && selectedId && !hasRule(matching, selectedId))
        return LocalRuleNote::SelectedNotCovered;
    const bool isOff = std::ranges::any_of(matching, [&selectedId](const LocalRule &rule) {
        return selectedId && rule.id == *selectedId && !rule.enabled;
    });
    return isOff ? LocalRuleNote::RuleOff : LocalRuleNote::None;
}

} // namespace krtek::networks
