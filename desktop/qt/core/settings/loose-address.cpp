// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/loose-address.h"

#include <QList>
#include <QRegularExpression>

#include <algorithm>
#include <optional>

using namespace Qt::StringLiterals;

namespace krtek::settings {
namespace {

using Groups = QList<uint>;

struct Range {
    Groups groups;
    int prefix;
};

const QList<Range> localV4{
    {{10}, 8}, {{172, 16}, 12}, {{192, 168}, 16}, {{169, 254}, 16}, {{127}, 8}};
const QList<Range> localV6{{{0xfe80}, 10}, {{0xfc00}, 7}, {{0, 0, 0, 0, 0, 0, 0, 1}, 128}};

// Nothing if one of the parts is not a number of this kind.
std::optional<Groups> numbers(const QStringList &parts, const QRegularExpression &kind, int base,
                              uint largest) {
    Groups groups;
    for (const auto &part : parts) {
        const uint number = part.toUInt(nullptr, base);
        if (!kind.match(part).hasMatch() || number > largest)
            return {};
        groups << number;
    }
    return groups;
}

std::optional<Groups> v4Groups(const QString &text) {
    static const QRegularExpression digits(u"\\A[0-9]{1,3}\\z"_s);
    const auto parts = text.split(u'.');
    return parts.size() == 4 ? numbers(parts, digits, 10, 255) : std::nullopt;
}

std::optional<Groups> v6Groups(const QString &text) {
    static const QRegularExpression digits(u"\\A[0-9a-fA-F]{1,4}\\z"_s);
    const auto halves = text.split(u"::"_s);
    if (halves.size() > 2)
        return {};
    const auto partsOf = [](const QString &half) {
        return half.isEmpty() ? QStringList() : half.split(u':');
    };
    auto parts = partsOf(halves.first());
    if (halves.size() == 2) {
        const auto end = partsOf(halves.last());
        // "::" stands for one group at least.
        if (parts.size() + end.size() > 7)
            return {};
        while (parts.size() + end.size() < 8)
            parts << u"0"_s;
        parts << end;
    }
    return parts.size() == 8 ? numbers(parts, digits, 16, 0xffff) : std::nullopt;
}

// The end of an IPv6 address can be written as an IPv4 one, there without zeros in front of a number.
QString withoutV4End(const QString &text) {
    const auto start = text.lastIndexOf(u':') + 1;
    const QString end = text.sliced(start);
    const auto groups = start > 0 ? v4Groups(end) : std::nullopt;
    if (!groups || u"%1.%2.%3.%4"_s.arg(groups->at(0))
                           .arg(groups->at(1))
                           .arg(groups->at(2))
                           .arg(groups->at(3)) != end)
        return text;
    return text.first(start) + QString::number(groups->at(0) << 8 | groups->at(1), 16) + u':' +
           QString::number(groups->at(2) << 8 | groups->at(3), 16);
}

// The IPv4 address that an IPv6 one of ::ffff:0:0/96 stands for.
std::optional<Groups> mappedV4(const Groups &v6) {
    if (v6.first(6) != Groups{0, 0, 0, 0, 0, 0xffff})
        return {};
    return Groups{v6[6] >> 8, v6[6] & 0xff, v6[7] >> 8, v6[7] & 0xff};
}

bool isIn(const Range &range, const Groups &groups, int bits) {
    for (int i = 0; i * bits < range.prefix; ++i) {
        const int rest = bits - qMin(range.prefix - i * bits, bits);
        if (groups.at(i) >> rest != range.groups.at(i) >> rest)
            return false;
    }
    return true;
}

} // namespace

AddressKind addressKind(const QString &text) {
    auto v4 = v4Groups(text);
    const auto v6 = v4 ? std::nullopt : v6Groups(withoutV4End(text));
    if (v6)
        v4 = mappedV4(*v6);
    if (!v4 && !v6)
        return AddressKind::Invalid;
    const bool isLocal = std::ranges::any_of(v4 ? localV4 : localV6, [&](const Range &range) {
        return isIn(range, v4 ? *v4 : *v6, v4 ? 8 : 16);
    });
    return isLocal ? AddressKind::Local : AddressKind::Public;
}

QString withoutLeadingZeros(const QString &text) {
    const auto groups = v4Groups(text);
    if (!groups)
        return text;
    QStringList parts;
    for (const uint group : *groups)
        parts << QString::number(group);
    return parts.join(u'.');
}

} // namespace krtek::settings
