// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/domain-name.h"

#include "private-networks/ip-range.h"

#include <QRegularExpression>
#include <QUrl>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

// A browser reads "127.1" and "0x7f.1" as addresses, and so does the service.
bool endsInANumber(const QString &domain) {
    static const QRegularExpression number(u"(^|\\.)(\\d+|0x[0-9a-f]*)$"_s);
    return domain.contains(number);
}

bool isLabel(const QString &label) {
    static const QRegularExpression form(
        u"^(xn--[a-z0-9-]*[a-z0-9]|(?!..--)[a-z0-9]([a-z0-9-]*[a-z0-9])?)$"_s);
    constexpr qsizetype longest = 63;
    return label.size() <= longest && form.match(label).hasMatch();
}

// Whether the encoded form of a label with other letters stands for a name that can be typed.
bool isDecodable(const QString &label) {
    if (!label.startsWith("xn--"_L1))
        return true;
    const QString decoded = QUrl::fromAce(label.toLatin1(), QUrl::IgnoreIDNWhitelist);
    return decoded != label && QUrl::toAce(decoded) == label.toLatin1();
}

} // namespace

std::optional<QString> normalizeDomain(const QString &input) {
    // Other characters of ASCII mean something else in addresses of the web.
    static const QRegularExpression foreign(u"[^A-Za-z0-9.\\x{80}-\\x{10ffff}-]"_s);
    QString text = input.trimmed();
    if (text.startsWith(u'.'))
        text.removeFirst();
    text = withoutFinalDot(text);
    if (text.isEmpty() || !text.isValidUtf16() || text.contains(foreign))
        return {};
    const QString domain = QString::fromLatin1(QUrl::toAce(text));
    constexpr qsizetype longest = 253;
    if (domain.isEmpty() || domain.size() > longest || endsInANumber(domain))
        return {};
    const bool isValid = std::ranges::all_of(domain.split(u'.'), [](const QString &label) {
        return isLabel(label) && isDecodable(label);
    });
    return isValid ? std::optional(domain + u'.') : std::nullopt;
}

QString domainText(const QString &domain) {
    return normalizeDomain(domain) == domain ? withoutFinalDot(domain) : domain;
}

std::optional<QString> normalizeDomainName(const QString &input) {
    if (input.trimmed().startsWith(u'.'))
        return {};
    const auto domain = normalizeDomain(input);
    return domain ? std::optional(withoutFinalDot(*domain)) : std::nullopt;
}

QString withoutFinalDot(const QString &domain) {
    return domain.endsWith(u'.') ? domain.chopped(1) : domain;
}

} // namespace krtek::networks
