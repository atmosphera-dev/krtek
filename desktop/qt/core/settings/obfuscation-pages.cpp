// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/obfuscation-pages.h"

#include "settings/settings-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::settings {
namespace {

const TextArguments wireGuard{{u"wireguard"_s, u"WireGuard"_s}, {u"wireGuard"_s, u"WireGuard"_s}};
const QList<relays::PortRange> everyPort{{.first = 1, .last = 65535}};

uint Obfuscation::*portMember(Route route) {
    switch (route) {
    case Route::WireguardPort:
        return &Obfuscation::wireGuardPort;
    case Route::Lwo:
        return &Obfuscation::lwoPort;
    case Route::Shadowsocks:
        return &Obfuscation::shadowsocksPort;
    default:
        return &Obfuscation::udp2tcpPort;
    }
}

QString portText(uint port, const Catalog &catalog) {
    return port == 0 ? catalog.text(translatable("", "Automatic")) : QString::number(port);
}

// "1-5, 8"
QString rangesText(const QList<relays::PortRange> &ranges) {
    QStringList texts;
    for (const auto &range : ranges)
        texts << (range.first == range.last ? QString::number(range.first)
                                            : u"%1-%2"_s.arg(range.first).arg(range.last));
    return texts.join(u", "_s);
}

QList<relays::PortRange> rangesFor(Route route, const QList<relays::PortRange> &ranges) {
    return route == Route::Shadowsocks ? everyPort : ranges;
}

} // namespace

QList<MethodRow> methodRows(const Obfuscation &obfuscation, const Catalog &catalog) {
    using enum ObfuscationMode;
    const auto wireGuardPort = translatable("wireguard-settings-view", "Port: %(port)s");
    const auto lwoPort = translatable("lwo-settings-view", "Port: %(port)s");
    // As in the Electron app, a method of a newer service is shown as "Automatic".
    const auto chosen = obfuscation.mode == Unknown ? Auto : obfuscation.mode;
    const auto row = [&](ObfuscationMode mode, const QString &title) {
        return MethodRow{.key = QString::number(int(mode)),
                         .title = title,
                         .isChosen = mode == chosen,
                         .mode = mode};
    };
    const auto rowWithPort = [&](ObfuscationMode mode, const QString &title, Route page,
                                 const Message &port, const QString &openText) {
        auto result = row(mode, title);
        result.port =
            catalog.text(port, {{u"port"_s, portText(obfuscation.*portMember(page), catalog)}});
        result.openText = openText;
        result.help =
            result.port + u", "_s +
            catalog.text(translatable("accessibility",
                                      "Use the right arrow key to focus the settings button."));
        result.page = page;
        return result;
    };
    return {
        row(Auto, obfuscationName(Auto, catalog)),
        rowWithPort(
            WireGuardPort, catalog.text(translatable("", "%(wireguard)s port"), wireGuard),
            Route::WireguardPort, wireGuardPort,
            catalog.text(translatable("accessibility", "%(wireguard)s port settings"), wireGuard)),
        rowWithPort(Lwo, obfuscationName(Lwo, catalog), Route::Lwo, lwoPort,
                    catalog.text(translatable("accessibility", "%(lwo)s settings"),
                                 {{u"lwo"_s, obfuscationName(Lwo, catalog)}})),
        row(Quic, obfuscationName(Quic, catalog)),
        rowWithPort(Shadowsocks, obfuscationName(Shadowsocks, catalog), Route::Shadowsocks,
                    wireGuardPort,
                    catalog.text(translatable("accessibility", "Shadowsocks settings"))),
        rowWithPort(Udp2Tcp, obfuscationName(Udp2Tcp, catalog), Route::UdpOverTcp, wireGuardPort,
                    catalog.text(translatable("accessibility", "UDP-over-TCP settings"))),
        row(Off, catalog.text(translatable("", "None"))),
    };
}

PortPage portPage(Route route, const Obfuscation &obfuscation,
                  const QList<relays::PortRange> &ranges, const Catalog &catalog) {
    const uint port = obfuscation.*portMember(route);
    const TextArguments valid{{u"portRanges"_s, rangesText(ranges)}};
    PortPage page{.port = int(port),
                  .placeholder = catalog.text(translatable("wireguard-settings-view", "Port"))};
    switch (route) {
    case Route::WireguardPort:
        page.title =
            catalog.text(translatable("wireguard-settings-view", "%(wireGuard)s port"), wireGuard);
        page.ports = {0, 51820, 53};
        page.takesOthers = true;
        page.help = {
            catalog.text(translatable("wireguard-settings-view",
                                      "The automatic setting will randomly choose from the valid "
                                      "port ranges shown below.")),
            catalog.text(translatable("wireguard-settings-view",
                                      "The custom port can be any value inside the valid ranges: "
                                      "%(portRanges)s."),
                         valid)};
        page.footer = catalog.text(
            translatable("wireguard-settings-view", "Valid ranges: %(portRanges)s"), valid);
        break;
    case Route::Lwo:
        page.title = obfuscationName(ObfuscationMode::Lwo, catalog);
        page.placeholder = catalog.text(translatable("lwo-settings-view", "Port"));
        page.ports = {0, 51820, 53};
        page.takesOthers = true;
        page.help = {
            catalog.text(translatable("lwo-settings-view",
                                      "The automatic setting will randomly choose from the valid "
                                      "port ranges shown below.")),
            catalog.text(translatable("lwo-settings-view",
                                      "The custom port can be any value inside the valid ranges: "
                                      "%(portRanges)s."),
                         valid)};
        page.footer =
            catalog.text(translatable("lwo-settings-view", "Valid ranges: %(portRanges)s"), valid);
        break;
    case Route::Shadowsocks:
        page.title = obfuscationName(ObfuscationMode::Shadowsocks, catalog);
        page.ports = {0};
        page.takesOthers = true;
        page.footer =
            catalog.text(translatable("wireguard-settings-view", "Valid range: %(min)s - %(max)s"),
                         {{u"min"_s, everyPort.first().first}, {u"max"_s, everyPort.first().last}});
        break;
    default:
        page.title = obfuscationName(ObfuscationMode::Udp2Tcp, catalog);
        page.ports = {0, 80, 443, 5001};
        page.help = {catalog.text(translatable("wireguard-settings-view",
                                               "Which TCP port the UDP-over-TCP obfuscation "
                                               "protocol should connect to on the VPN server."))};
        break;
    }
    if (page.takesOthers && !page.ports.contains(page.port))
        page.otherPort = QString::number(port);
    return page;
}

Obfuscation withPort(Obfuscation obfuscation, Route route, uint port) {
    obfuscation.*portMember(route) = port;
    return obfuscation;
}

std::optional<uint> portOf(Route route, const QString &text,
                           const QList<relays::PortRange> &ranges) {
    bool isNumber = false;
    const uint port = text.toUInt(&isNumber);
    if (!isNumber)
        return {};
    for (const auto &range : rangesFor(route, ranges)) {
        if (port >= range.first && port <= range.last)
            return port;
    }
    return {};
}

} // namespace krtek::settings
