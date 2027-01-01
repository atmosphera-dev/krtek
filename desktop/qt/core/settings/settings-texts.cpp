// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/settings-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::settings {

QString onOrOffText(bool on, const Catalog &catalog) {
    return on ? catalog.text(translatable("", "On")) : catalog.text(translatable("", "Off"));
}

QString digitsOf(const QString &text) {
    QString digits;
    for (const QChar character : text) {
        if (character >= u'0' && character <= u'9')
            digits += character;
    }
    return digits;
}

QString obfuscationName(ObfuscationMode mode, const Catalog &catalog) {
    using enum ObfuscationMode;
    switch (mode) {
    case Lwo:
        return u"LWO"_s;
    case Quic:
        return u"QUIC"_s;
    case Shadowsocks:
        return catalog.text(translatable("wireguard-settings-view", "Shadowsocks"));
    case Udp2Tcp:
        return catalog.text(translatable("wireguard-settings-view", "UDP-over-TCP"));
    case WireGuardPort:
        return catalog.text(translatable("wireguard-settings-view", "%(wireguard)s port"),
                            {{u"wireguard"_s, u"WireGuard"_s}});
    case Off:
        return catalog.text(translatable("", "Off"));
    case Auto:
        return catalog.text(translatable("", "Automatic"));
    case Unknown:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

bool canChooseRelays(const RelaySettings &relay) {
    return !std::holds_alternative<std::monostate>(relay);
}

RelayChoice relayChoiceOf(const RelaySettings &relay) {
    const auto *choice = std::get_if<RelayChoice>(&relay);
    return choice ? *choice : RelayChoice();
}

} // namespace krtek::settings
