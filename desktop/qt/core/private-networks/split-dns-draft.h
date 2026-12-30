// SPDX-License-Identifier: GPL-3.0-or-later
// The settings of split DNS while they are edited, in their own editor or with an import.
#pragma once

#include "private-networks/split-dns.h"

namespace krtek::networks {

struct SplitDnsDraft {
    bool enabled = false;
    QStringList domains{}; // as typed, also empty ones
    QString resolver{};
    SplitDnsPath path = SplitDnsPath::Local;
    std::optional<QString> localRuleId{};
    std::optional<QString> tunnelId{};
    // False keeps the format of old settings, for a service that knows no other.
    bool explicitPath = false;
    // The user picked the rule, so it isn't replaced by one that fits the server better.
    bool explicitLocalRule = false;
    // The server came from the WireGuard profile and wasn't changed.
    bool importedResolver = false;
    // Stored settings name a tunnel although they don't use it.
    bool strayTunnel = false;

    bool operator==(const SplitDnsDraft &) const = default;
};

SplitDnsDraft splitDnsDraft(const SplitDns &splitDns);
// What a first setup starts with, preferring a server that every path can reach.
SplitDnsDraft initialSplitDnsDraft(const Policy &policy, const std::optional<DnsTunnel> &tunnel);
// Empty fields don't make a draft different.
bool sameSplitDnsDraft(const SplitDnsDraft &a, const SplitDnsDraft &b);
// Whether they mean the same. With every change of the settings, the service also writes the domains in
// its own way, and each only once.
bool sameSplitDnsMeaning(const SplitDnsDraft &a, const SplitDnsDraft &b);

// The choices in the list of connections. An import is about its tunnel, so it can't be left out.
QList<SplitDnsPath> splitDnsPaths(bool hasTunnel, bool hasLocalRule, bool importing = false);
SplitDnsDraft withPath(SplitDnsDraft draft, SplitDnsPath path,
                       const std::optional<DnsTunnel> &tunnel, bool explicitPath);
SplitDnsDraft withResolver(SplitDnsDraft draft, const QString &resolver);
SplitDnsDraft withLocalRule(SplitDnsDraft draft, const QString &ruleId);
// The stored choice no longer works, so none of the choices is shown as selected.
bool needsPathSelection(const SplitDnsDraft &draft, const std::optional<DnsTunnel> &tunnel);

// The rules that contain the server. Without one, the only rule there is.
QList<LocalRule> rulesForResolver(const QList<LocalRule> &rules,
                                  const std::optional<QString> &resolver);
std::optional<QString> selectedLocalRuleId(const SplitDnsDraft &draft,
                                           const QList<LocalRule> &rules);

MaybeProblem domainProblem(const SplitDnsDraft &draft, const QString &domain);
MaybeProblem resolverProblem(const SplitDnsDraft &draft, const std::optional<DnsTunnel> &tunnel);
// The first thing to correct, in the order of the fields on the screen.
MaybeProblem splitDnsProblem(const SplitDnsDraft &draft, const QList<LocalRule> &rules,
                             const std::optional<DnsTunnel> &tunnel);

// The settings with only split DNS replaced, or nothing if something has to be corrected. `policy` can have
// a rule that is not in `saved` yet.
std::optional<Policy> withSplitDns(const Policy &policy, const SplitDnsDraft &draft,
                                   const Policy &saved);
// Split DNS to save together with an import. The service fills in the id of the new tunnel.
std::optional<SplitDns> splitDnsForImport(const SplitDnsDraft &draft, const QList<LocalRule> &rules,
                                          const ImportPreview &preview);

enum class LocalRuleNote { None, NeedsResolver, NotCovered, SelectedNotCovered, RuleOff };
// What there is to say about the local network that split DNS uses, if anything.
LocalRuleNote localRuleNote(const SplitDnsDraft &draft, const QList<LocalRule> &rules);

} // namespace krtek::networks
