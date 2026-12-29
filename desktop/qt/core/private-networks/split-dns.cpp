// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/split-dns.h"

#include "private-networks/domain-name.h"
#include "private-networks/ip-range.h"

#include <algorithm>

namespace krtek::networks {
namespace {

using enum SplitDnsFault;

bool isUnicastHost(const Address &address) {
    const auto isZero = [](quint8 byte) { return byte == 0; };
    if (std::ranges::all_of(address, isZero))
        return false;
    if (address.size() == 4) {
        const bool isMulticast = address[0] >= 224 && address[0] < 240;
        const bool isBroadcast =
            std::ranges::all_of(address, [](quint8 byte) { return byte == 255; });
        return address[0] != 127 && !isMulticast && !isBroadcast;
    }
    const bool isLoopback =
        address.last() == 1 && std::ranges::all_of(address.first(address.size() - 1), isZero);
    return !isLoopback && address[0] != 0xff;
}

bool anyContains(const QStringList &ranges, const Address &address) {
    return std::ranges::any_of(ranges, [&address](const QString &range) {
        const RangeResult result = parseNetwork(range);
        const auto *cidr = std::get_if<Cidr>(&result);
        return cidr && cidrContains(*cidr, address);
    });
}

// Whether the rule or tunnel is turned on doesn't matter; saving never turns one on.
std::optional<SplitDnsFault> localPathFault(const std::optional<QString> &id,
                                            const QList<LocalRule> &rules,
                                            const QString &resolver) {
    if (!id)
        return MissingAssociation;
    const auto rule = std::ranges::find(rules, *id, &LocalRule::id);
    if (rule == rules.end())
        return UnknownAssociation;
    return ruleCovers(*rule, resolver) ? std::nullopt : std::optional(ResolverNotCovered);
}

std::optional<SplitDnsFault> tunnelPathFault(const std::optional<SplitDns::Tunnel> &chosen,
                                             const QList<Tunnel> &tunnels,
                                             const QString &resolver) {
    if (!chosen || !chosen->id)
        return MissingAssociation;
    const auto tunnel = std::ranges::find(tunnels, *chosen->id, &Tunnel::id);
    if (tunnel == tunnels.end())
        return UnknownAssociation;
    return canReachThrough(dnsTunnel(*tunnel), resolver) ? std::nullopt
                                                         : std::optional(TunnelCannotReachResolver);
}

} // namespace

DnsTunnel dnsTunnel(const Tunnel &tunnel) {
    return {.id = tunnel.id,
            .enabled = tunnel.enabled,
            .dnsServers = tunnel.dnsServers,
            .addresses = tunnel.addresses,
            .allowedIps = tunnel.allowedIps};
}

DnsTunnel dnsTunnel(const ImportPreview &preview) {
    return {.id = preview.draftId,
            .enabled = false,
            .dnsServers = preview.dnsServers,
            .addresses = preview.addresses,
            .allowedIps = preview.allowedIps};
}

bool usesLocal(SplitDnsPath path) {
    return path != SplitDnsPath::Tunnel;
}

bool usesTunnel(SplitDnsPath path) {
    return path != SplitDnsPath::Local;
}

bool canReachThrough(const DnsTunnel &tunnel, const QString &resolver) {
    const auto address = parseAddress(resolver);
    if (!address || !isUnicastHost(*address))
        return false;
    bool hasFamily = false;
    for (const QString &text : tunnel.addresses) {
        const auto assigned = parseAddress(text.section(u'/', 0, 0));
        if (assigned == address)
            return false;
        hasFamily = hasFamily || (assigned && assigned->size() == address->size());
    }
    return hasFamily && anyContains(tunnel.allowedIps, *address);
}

bool ruleCovers(const LocalRule &rule, const QString &resolver) {
    const auto address = parseAddress(resolver);
    return address && anyContains(rule.ranges, *address);
}

std::optional<SplitDnsPath> effectivePath(const SplitDns &splitDns) {
    const SplitDnsPath path =
        splitDns.path.value_or(splitDns.tunnel ? SplitDnsPath::Tunnel : SplitDnsPath::Local);
    const bool conflicts =
        (!usesLocal(path) && splitDns.localRuleId) || (!usesTunnel(path) && splitDns.tunnel);
    return conflicts ? std::nullopt : std::optional(path);
}

std::optional<SplitDnsFault> splitDnsFault(const SplitDns &splitDns, const QList<LocalRule> &rules,
                                           const QList<Tunnel> &tunnels) {
    const auto path = effectivePath(splitDns);
    if (!std::ranges::all_of(splitDns.suffixes, [](const QString &suffix) {
            return normalizeDomain(suffix).has_value();
        }))
        return InvalidDomain;
    if (!path)
        return ConflictingPaths;
    if (!splitDns.enabled)
        return {};
    if (splitDns.suffixes.isEmpty())
        return MissingDomain;
    const auto resolver = normalizeAddress(splitDns.resolver.value_or(QString()));
    if (!resolver)
        return MissingResolver;
    std::optional<SplitDnsFault> fault;
    if (usesLocal(*path))
        fault = localPathFault(splitDns.localRuleId, rules, *resolver);
    if (!fault && usesTunnel(*path))
        fault = tunnelPathFault(splitDns.tunnel, tunnels, *resolver);
    return fault;
}

} // namespace krtek::networks
