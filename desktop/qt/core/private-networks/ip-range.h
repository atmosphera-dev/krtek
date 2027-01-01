// SPDX-License-Identifier: GPL-3.0-or-later
// Numeric addresses and ranges, with the same rules as Android's LocalCidr. Nothing in here looks
// up names.
#pragma once

#include <QList>
#include <QString>

#include <optional>
#include <variant>

namespace krtek::networks {

// 4 or 16 bytes.
using Address = QList<quint8>;

struct Cidr {
    Address address{};
    int prefix = 0;

    bool operator==(const Cidr &) const = default;
};

enum class RangeProblem { Malformed, OutsideLocalScope };

// The range has bits behind its prefix. This is the network that was probably meant.
struct SuggestedRange {
    QString range{};

    bool operator==(const SuggestedRange &) const = default;
};

using RangeResult = std::variant<Cidr, SuggestedRange, RangeProblem>;

// Strict: no leading zeros, no names, no zones.
std::optional<Address> parseAddress(QStringView text);
// The one spelling of an address, as in RFC 5952.
QString formatAddress(const Address &address);
QString formatCidr(const Cidr &cidr);

Cidr networkContaining(const Address &address, int prefix);
bool cidrContains(const Cidr &cidr, const Address &address);
// What is left of a network without the others, in as few networks as possible.
QList<Cidr> subtractCidrs(const Cidr &cidr, const QList<Cidr> &others);

// An address with a prefix length. Host bits are kept.
std::optional<Cidr> parsePrefix(QStringView text);
// A network without host bits.
RangeResult parseNetwork(QStringView text);
// The private and link-local ranges.
const QList<Cidr> &localScopes();
// A network that lies completely in one of them.
RangeResult parseLocalCidr(QStringView text);

// The one spelling of a numeric address, or nothing for anything else.
std::optional<QString> normalizeAddress(QStringView text);
// Accepts host bits and gives the network, for the conditions of the tunnel.
std::optional<QString> normalizeIpv4Cidr(QStringView text);

} // namespace krtek::networks
