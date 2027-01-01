// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/routed-ranges.h"

#include "private-networks/ip-range.h"

#include <QSet>

#include <algorithm>

namespace krtek::networks {
namespace {

std::optional<Cidr> networkOf(const QString &range) {
    const RangeResult result = parseNetwork(range);
    const auto *cidr = std::get_if<Cidr>(&result);
    return cidr ? std::optional(*cidr) : std::nullopt;
}

QList<Cidr> networksOf(const QStringList &ranges) {
    QList<Cidr> networks;
    for (const QString &range : ranges) {
        if (const auto network = networkOf(range))
            networks << *network;
    }
    return networks;
}

// The same range can be spelled in different ways in IPv6.
QString canonicalRange(const QString &range) {
    const auto network = networkOf(range);
    return network ? formatCidr(*network) : range;
}

QStringList canonicalRanges(const QStringList &ranges) {
    QStringList canonical;
    for (const QString &range : ranges)
        canonical << canonicalRange(range);
    return canonical;
}

QStringList partsOutside(const QStringList &ranges, const QList<Cidr> &others) {
    QStringList outside;
    for (const Cidr &range : networksOf(ranges)) {
        for (const Cidr &part : subtractCidrs(range, others))
            outside << formatCidr(part);
    }
    return outside;
}

} // namespace

std::optional<QString> suggestedRange(const QStringList &addresses) {
    QList<Address> parsed;
    for (const QString &text : addresses) {
        if (const auto address = parseAddress(text.section(u'/', 0, 0)))
            parsed << *address;
    }
    if (parsed.isEmpty())
        return {};
    const auto ipv4 = std::ranges::find(parsed, 4, &Address::size);
    const Address address = ipv4 == parsed.end() ? parsed.first() : *ipv4;
    return formatCidr(networkContaining(address, address.size() == 4 ? 24 : 64));
}

QStringList initialRanges(const ImportPreview &preview) {
    if (!preview.routedRanges.isEmpty())
        return preview.routedRanges;
    const auto suggestion = suggestedRange(preview.addresses);
    return suggestion ? QStringList{*suggestion} : QStringList();
}

QStringList defaultRoutes(const QStringList &allowedIps) {
    QStringList routes;
    for (const QString &range : allowedIps) {
        if (rangeProblem(range) == EditorProblem::DefaultRoute)
            routes << range;
    }
    return routes;
}

MaybeProblem rangeProblem(const QString &text) {
    if (text.isEmpty())
        return {};
    const auto network = networkOf(text);
    if (!network)
        return EditorProblem::RangeInvalid;
    return network->prefix == 0 ? MaybeProblem(EditorProblem::DefaultRoute) : std::nullopt;
}

MaybeProblem rangesProblem(const QStringList &ranges, const Policy &policy) {
    QSet<QString> local;
    for (const LocalRule &rule : policy.rules) {
        for (const QString &range : rule.ranges)
            local << canonicalRange(range);
    }
    QSet<QString> seen;
    for (const QString &range : ranges) {
        if (range.isEmpty())
            return EditorProblem::RangeInvalid;
        if (const auto problem = rangeProblem(range))
            return problem;
        const QString canonical = canonicalRange(range);
        if (local.contains(canonical))
            return EditorProblem::RangeIsLocal;
        if (seen.contains(canonical))
            return EditorProblem::RangeDuplicate;
        seen << canonical;
    }
    return {};
}

QStringList rangesOutside(const QStringList &ranges, const QStringList &allowedIps) {
    return partsOutside(ranges, networksOf(allowedIps));
}

QStringList publicParts(const QStringList &ranges) {
    return partsOutside(ranges, localScopes());
}

bool sameRanges(const QStringList &a, const QStringList &b) {
    return canonicalRanges(a) == canonicalRanges(b);
}

} // namespace krtek::networks
