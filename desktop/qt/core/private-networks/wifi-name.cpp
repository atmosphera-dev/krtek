// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/wifi-name.h"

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

} // namespace krtek::networks
