// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/vpn-page.h"

#include "settings/dns-options.h"
#include "settings/settings-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::settings {
namespace {

constexpr uint leastMtu = 1280;
constexpr uint largestMtu = 1420;
const QList<std::optional<relays::IpVersion>> ipVersions{std::nullopt, relays::IpVersion::V4,
                                                         relays::IpVersion::V6};

QString titleOf(Blocker blocker, const Catalog &catalog) {
    switch (blocker) {
    case Blocker::Ads:
        return catalog.text(translatable("vpn-settings-view", "Ads"));
    case Blocker::Trackers:
        return catalog.text(translatable("vpn-settings-view", "Trackers"));
    case Blocker::Malware:
        return catalog.text(translatable("vpn-settings-view", "Malware"));
    case Blocker::Gambling:
        return catalog.text(translatable("vpn-settings-view", "Gambling"));
    case Blocker::AdultContent:
        return catalog.text(translatable("vpn-settings-view", "Adult content"));
    case Blocker::SocialMedia:
        return catalog.text(translatable("vpn-settings-view", "Social media"));
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace

QList<BlockerRow> blockerRows(const DnsOptions &dns, const Catalog &catalog) {
    using enum Blocker;
    QList<BlockerRow> rows;
    for (const auto blocker : {Ads, Trackers, Malware, Gambling, AdultContent, SocialMedia}) {
        rows.append({.key = QString::number(rows.size()),
                     .title = titleOf(blocker, catalog),
                     .isOn = dns.state != DnsState::Custom && isBlocking(dns, blocker)});
    }
    rows[int(Malware)].help = catalog.text(translatable(
        "vpn-settings-view", "Warning: The malware blocker is not an anti-virus and should not be "
                             "treated as such, this is just an extra layer of protection."));
    return rows;
}

VpnPage vpnPage(const Settings &settings, const Catalog &catalog) {
    const auto &tunnel = settings.tunnelOptions;
    return {.canBlock = tunnel.dns.state != DnsState::Custom,
            .ipv6 = tunnel.enableIpv6,
            .quantumResistant = tunnel.quantumResistance == QuantumResistance::On,
            .antiCensorship = obfuscationName(settings.obfuscation.mode, catalog),
            .ipVersions = {catalog.text(translatable("", "Automatic")),
                           catalog.text(translatable("", "IPv4")),
                           catalog.text(translatable("", "IPv6"))},
            .ipVersion = canChooseRelays(settings.relay)
                             ? int(ipVersions.indexOf(relayChoiceOf(settings.relay).ipVersion))
                             : -1,
            .canChooseIpVersion = canChooseRelays(settings.relay),
            .mtu = tunnel.mtu == 0 ? QString() : QString::number(tunnel.mtu),
            .mtuHelp = catalog.text(
                translatable("wireguard-settings-view",
                             "Set %(wireguard)s MTU value. Valid range: %(min)d - %(max)d."),
                {{u"wireguard"_s, u"WireGuard"_s}, {u"min"_s, leastMtu}, {u"max"_s, largestMtu}})};
}

std::optional<relays::IpVersion> ipVersionAt(int position) {
    return ipVersions.value(position);
}

std::optional<uint> mtuOf(const QString &text) {
    if (text.isEmpty())
        return 0;
    const uint mtu = text.toUInt();
    return mtu >= leastMtu && mtu <= largestMtu ? std::optional(mtu) : std::nullopt;
}

} // namespace krtek::settings
