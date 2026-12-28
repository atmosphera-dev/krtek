// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/wifi-name.h"

#include <QRegularExpression>
#include <QStringDecoder>

using namespace Qt::StringLiterals;

namespace krtek::networks {

std::optional<WifiName> wifiNameFromBytes(const QByteArray &bytes) {
    constexpr qsizetype longest = 32;
    if (bytes.isEmpty() || bytes.size() > longest)
        return {};
    return QString::fromLatin1(bytes.toHex());
}

std::optional<WifiName> wifiNameFromHex(const QString &text) {
    // fromHex() skips what isn't hex, so only a text that comes back the same is one.
    const auto name = wifiNameFromBytes(QByteArray::fromHex(text.toLatin1()));
    return name == text.toLower() ? name : std::nullopt;
}

QByteArray wifiNameBytes(const WifiName &name) {
    return QByteArray::fromHex(name.toLatin1());
}

QString wifiNameText(const WifiName &name) {
    static const QRegularExpression unsafe(
        u"[\\p{Cc}\\x{2028}\\x{2029}\\x{200e}\\x{200f}\\x{202a}-\\x{202e}\\x{2066}-\\x{2069}]"_s,
        QRegularExpression::UseUnicodePropertiesOption);
    // A byte order mark is part of the name.
    QStringDecoder decoder(QStringDecoder::Utf8, QStringDecoder::Flag::Stateless |
                                                     QStringDecoder::Flag::ConvertInitialBom);
    const QString text = decoder(wifiNameBytes(name));
    QString shown = decoder.hasError() ? name : text;
    return shown.replace(unsafe, QString(QChar::ReplacementCharacter));
}

} // namespace krtek::networks
