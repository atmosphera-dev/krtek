// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/active-features.h"

#include "home/home-texts.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::home {

QList<tunnel::Feature> sortFeatures(QList<tunnel::Feature> features) {
    features.removeAll(tunnel::Feature::Unknown);
    // The order of the enum is the order of priority.
    std::ranges::sort(features);
    return features;
}

QList<FeatureRow> updateFeatureRows(const QList<FeatureRow> &rows,
                                    const QList<tunnel::Feature> &features) {
    QList<FeatureRow> updated;
    for (const auto &row : rows)
        updated << FeatureRow{row.feature, features.contains(row.feature)};
    for (const auto feature : sortFeatures(features)) {
        if (std::ranges::find(updated, feature, &FeatureRow::feature) == updated.end())
            updated << FeatureRow{feature, true};
    }
    return updated;
}

QString featureName(tunnel::Feature feature, const Catalog &catalog) {
    using enum tunnel::Feature;
    switch (feature) {
    case Daita:
        return u"DAITA"_s;
    case QuantumResistance:
        return catalog.text(translatable("", "Quantum resistance"));
    case Multihop:
        return catalog.text(translatable("", "Multihop"));
    case MultihopAuto:
        return catalog.text(translatable("connect-view", "Automatic multihop"));
    case SplitTunneling:
        return splitTunnelingName;
    case LockdownMode:
        return catalog.text(translatable("vpn-settings-view", "Lockdown mode"));
    case Udp2Tcp:
        return catalog.text(translatable("wireguard-settings-view", "UDP-over-TCP"));
    case Shadowsocks:
        return catalog.text(translatable("wireguard-settings-view", "Shadowsocks"));
    case Quic:
        return u"QUIC"_s;
    case Lwo:
        return u"LWO"_s;
    case WireGuardPort:
        return catalog.text(translatable("", "%(wireguard)s port"),
                            {{u"wireguard"_s, wireGuardName}});
    case LanSharing:
        return catalog.text(translatable("vpn-settings-view", "Local network sharing"));
    case DnsContentBlockers:
        return catalog.text(translatable("vpn-settings-view", "DNS content blockers"));
    case CustomDns:
        return catalog.text(translatable("", "Custom DNS"));
    case ServerIpOverride:
        return catalog.text(translatable("settings-import", "Server IP override"));
    case CustomMtu:
        return catalog.text(translatable("wireguard-settings-view", "MTU"));
    case Unknown:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

QString featureNames(const QList<tunnel::Feature> &features, const Catalog &catalog) {
    QStringList names;
    for (const auto feature : sortFeatures(features))
        names << featureName(feature, catalog);
    return names.isEmpty() ? catalog.text(translatable("", "None")) : names.join(u", ");
}

SettingPlace settingOf(tunnel::Feature feature) {
    using enum tunnel::Feature;
    switch (feature) {
    case Daita:
        return {.route = Route::DaitaSettings, .row = u"daita-enable-setting"_s};
    case Multihop:
    case MultihopAuto:
        return {.route = Route::MultihopSettings, .row = u"multihop-setting"_s};
    case QuantumResistance:
        return {.route = Route::VpnSettings, .row = u"quantum-resistant-setting"_s};
    case CustomDns:
        return {.route = Route::VpnSettings, .row = u"custom-dns-settings"_s};
    case CustomMtu:
        return {.route = Route::VpnSettings, .row = u"mtu-setting"_s};
    case DnsContentBlockers:
        return {.route = Route::VpnSettings,
                .row = u"dns-blocker-setting"_s,
                .section = u"dns-blocker-setting"_s};
    case SplitTunneling:
        return {.route = Route::SplitTunneling};
    case LockdownMode:
        return {.route = Route::AutoConnect};
    case LanSharing:
        return {.route = Route::LocalNetworkSharing};
    case ServerIpOverride:
        return {.route = Route::SettingsImport};
    case Udp2Tcp:
    case Shadowsocks:
    case Quic:
    case Lwo:
    case WireGuardPort:
        return {.route = Route::AntiCensorship, .row = u"obfuscation-setting"_s};
    case Unknown:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::home
