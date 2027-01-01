// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/ip-range.h"

#include <algorithm>
#include <array>

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

bool isDigit(QChar character) {
    return character >= u'0' && character <= u'9';
}

bool isHexDigit(QChar character) {
    const char16_t lower = character.unicode() | 0x20;
    return isDigit(character) || (lower >= u'a' && lower <= u'f');
}

std::optional<quint8> parseIpv4Part(QStringView text) {
    const bool hasForm = !text.isEmpty() && text.size() <= 3 &&
                         std::ranges::all_of(text, isDigit) &&
                         (text.size() == 1 || text.front() != u'0');
    const int value = hasForm ? text.toInt() : 256;
    return value <= 255 ? std::optional(quint8(value)) : std::nullopt;
}

std::optional<Address> parseIpv4(QStringView text) {
    const auto parts = text.split(u'.');
    if (parts.size() != 4)
        return {};
    Address address;
    for (const QStringView part : parts) {
        const auto value = parseIpv4Part(part);
        if (!value)
            return {};
        address << *value;
    }
    return address;
}

// The bytes of "1:2:3". An IPv4 address is only allowed at the very end.
std::optional<Address> parseGroups(QStringView text, bool allowIpv4) {
    Address address;
    if (text.isEmpty())
        return address;
    const auto groups = text.split(u':');
    for (qsizetype i = 0; i < groups.size(); ++i) {
        const QStringView group = groups[i];
        if (group.contains(u'.')) {
            const auto ipv4 = allowIpv4 && i == groups.size() - 1 ? parseIpv4(group) : std::nullopt;
            if (!ipv4)
                return {};
            address << *ipv4;
        } else if (!group.isEmpty() && group.size() <= 4 &&
                   std::ranges::all_of(group, isHexDigit)) {
            const int word = group.toInt(nullptr, 16);
            address << quint8(word >> 8) << quint8(word & 255);
        } else {
            return {};
        }
    }
    return address;
}

std::optional<Address> parseIpv6(QStringView text) {
    const qsizetype gap = text.indexOf("::"_L1);
    if (gap < 0) {
        const auto address = parseGroups(text, true);
        return address && address->size() == 16 ? address : std::nullopt;
    }
    const auto left = parseGroups(text.first(gap), false);
    const auto right = parseGroups(text.sliced(gap + 2), true);
    // The gap stands for at least one group.
    if (!left || !right || left->size() + right->size() > 14)
        return {};
    return *left + Address(16 - left->size() - right->size(), 0) + *right;
}

struct Run {
    qsizetype start = 0;
    qsizetype length = 0;
};

// A single group of zeros is written out, as in RFC 5952.
Run longestRunOfZeros(const QList<int> &words) {
    Run best;
    Run run;
    for (qsizetype i = 0; i < words.size(); ++i) {
        run = words[i] ? Run{i + 1, 0} : Run{run.start, run.length + 1};
        if (run.length > std::max<qsizetype>(best.length, 1))
            best = run;
    }
    return best;
}

QString formatWords(const QList<int> &words) {
    QStringList texts;
    for (const int word : words)
        texts << QString::number(word, 16);
    return texts.join(u':');
}

bool cidrCovers(const Cidr &outer, const Cidr &inner) {
    return outer.prefix <= inner.prefix && cidrContains(outer, inner.address);
}

std::array<Cidr, 2> halvesOf(const Cidr &cidr) {
    Cidr lower{.address = cidr.address, .prefix = cidr.prefix + 1};
    Cidr upper = lower;
    upper.address[cidr.prefix / 8] |= quint8(0x80 >> (cidr.prefix % 8));
    return {lower, upper};
}

} // namespace

std::optional<Address> parseAddress(QStringView text) {
    return text.contains(u':') ? parseIpv6(text) : parseIpv4(text);
}

QString formatAddress(const Address &address) {
    if (address.size() == 4) {
        QStringList parts;
        for (const quint8 part : address)
            parts << QString::number(part);
        return parts.join(u'.');
    }
    QList<int> words;
    for (qsizetype i = 0; i + 1 < address.size(); i += 2)
        words << (address[i] << 8 | address[i + 1]);
    const Run zeros = longestRunOfZeros(words);
    if (zeros.length == 0)
        return formatWords(words);
    return formatWords(words.first(zeros.start)) + "::"_L1 +
           formatWords(words.sliced(zeros.start + zeros.length));
}

QString formatCidr(const Cidr &cidr) {
    return formatAddress(cidr.address) + u'/' + QString::number(cidr.prefix);
}

Cidr networkContaining(const Address &address, int prefix) {
    Cidr network{.address = address, .prefix = prefix};
    for (qsizetype i = 0; i < address.size(); ++i) {
        const int bits = std::clamp(prefix - int(i) * 8, 0, 8);
        network.address[i] = quint8(address[i] & (0xff << (8 - bits)));
    }
    return network;
}

bool cidrContains(const Cidr &cidr, const Address &address) {
    return cidr.address.size() == address.size() &&
           networkContaining(address, cidr.prefix).address == cidr.address;
}

QList<Cidr> subtractCidrs(const Cidr &cidr, const QList<Cidr> &others) {
    QList<Cidr> inside;
    for (const Cidr &other : others) {
        if (cidrCovers(other, cidr))
            return {};
        if (cidrCovers(cidr, other))
            inside << other;
    }
    if (inside.isEmpty())
        return {cidr};
    QList<Cidr> left;
    for (const Cidr &half : halvesOf(cidr))
        left << subtractCidrs(half, inside);
    return left;
}

std::optional<Cidr> parsePrefix(QStringView text) {
    const auto parts = text.split(u'/');
    if (parts.size() != 2 || parts[1].isEmpty() || !std::ranges::all_of(parts[1], isDigit))
        return {};
    const auto address = parseAddress(parts[0]);
    bool fits = false;
    const int prefix = parts[1].toInt(&fits);
    if (!address || !fits || prefix > address->size() * 8)
        return {};
    return Cidr{.address = *address, .prefix = prefix};
}

RangeResult parseNetwork(QStringView text) {
    const auto parsed = parsePrefix(text);
    if (!parsed)
        return RangeProblem::Malformed;
    const Cidr network = networkContaining(parsed->address, parsed->prefix);
    if (network != *parsed)
        return SuggestedRange{formatCidr(network)};
    return network;
}

const QList<Cidr> &localScopes() {
    static const QList<Cidr> scopes{
        Cidr{*parseAddress(u"10.0.0.0"), 8},     Cidr{*parseAddress(u"172.16.0.0"), 12},
        Cidr{*parseAddress(u"192.168.0.0"), 16}, Cidr{*parseAddress(u"169.254.0.0"), 16},
        Cidr{*parseAddress(u"fc00::"), 7},       Cidr{*parseAddress(u"fe80::"), 10},
    };
    return scopes;
}

RangeResult parseLocalCidr(QStringView text) {
    const RangeResult result = parseNetwork(text);
    const auto *cidr = std::get_if<Cidr>(&result);
    if (!cidr)
        return result;
    const bool isLocal = std::ranges::any_of(localScopes(), [cidr](const Cidr &scope) {
        return cidr->prefix >= scope.prefix && cidrContains(scope, cidr->address);
    });
    return isLocal ? result : RangeProblem::OutsideLocalScope;
}

std::optional<QString> normalizeAddress(QStringView text) {
    const auto address = parseAddress(text);
    return address ? std::optional(formatAddress(*address)) : std::nullopt;
}

std::optional<QString> normalizeIpv4Cidr(QStringView text) {
    const auto parsed = parsePrefix(text.trimmed());
    if (!parsed || parsed->address.size() != 4)
        return {};
    return formatCidr(networkContaining(parsed->address, parsed->prefix));
}

} // namespace krtek::networks
