// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/settings-overview.h"

#include "home/home-texts.h"
#include "settings/settings-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::settings {
namespace {

QString valueText(Multihop multihop, const Catalog &catalog) {
    switch (multihop) {
    case Multihop::WhenNeeded:
        return catalog.text(translatable("settings-view", "When needed"));
    case Multihop::Always:
        return catalog.text(translatable("settings-view", "Always"));
    case Multihop::Never:
        return catalog.text(translatable("settings-view", "Never"));
    }
    Q_UNREACHABLE_RETURN({});
}

QList<OverviewRow> mullvadRows(const OverviewInput &input, const Catalog &catalog) {
    return {{.key = u"mullvad-settings"_s,
             .title = catalog.text(translatable("settings-view", "Mullvad settings")),
             .iconName = u"tune"_s,
             .isUsable = input.hasAccount,
             .target = Route::VpnSettings},
            {.key = u"daita"_s,
             .title = daitaName,
             .iconName = u"shield"_s,
             .value = onOrOffText(input.settings.tunnelOptions.daita, catalog),
             .isUsable = input.hasAccount,
             .target = Route::DaitaSettings},
            {.key = u"multihop"_s,
             .title = catalog.text(translatable("settings-view", "Multihop")),
             .iconName = u"fork-right"_s,
             .value = canChooseRelays(input.settings.relay)
                          ? valueText(relayChoiceOf(input.settings.relay).multihop, catalog)
                          : QString(),
             .isUsable = input.hasAccount,
             .target = Route::MultihopSettings},
            {.key = u"api-access"_s,
             .title = catalog.text(translatable("settings-view", "API access")),
             .iconName = u"code"_s,
             .target = Route::ApiAccessMethods}};
}

QList<OverviewRow> wireGuardRows(const OverviewInput &input, const Catalog &catalog) {
    const auto &policy = input.settings.privateNetworks;
    const auto tunnel = policy ? networks::tunnelOf(*policy) : std::nullopt;
    QString splitDns;
    if (networks::splitDnsNeedsAttention(input.condition, input.splitDnsState))
        splitDns = catalog.text(translatable("split-dns-feature", "Needs attention"));
    else if (policy)
        splitDns = onOrOffText(policy->splitDns.enabled, catalog);
    return {{.key = u"wireguard-settings"_s,
             .title = catalog.text(translatable("settings-view", "WireGuard settings")),
             .iconName = u"vpn-key"_s,
             .value = tunnel ? onOrOffText(tunnel->enabled, catalog) : QString(),
             .target = Route::WireGuardSettings},
            {.key = u"split-dns"_s,
             .title = catalog.text(translatable("settings-view", "Split DNS")),
             .iconName = u"storage"_s,
             .value = splitDns,
             .target = Route::SplitDns}};
}

QList<OverviewRow> vpnRows(const OverviewInput &input, const Catalog &catalog) {
    return {{.key = u"split-tunneling"_s,
             .title = home::splitTunnelingName,
             .iconName = u"fork-right"_s,
             .isUsable = input.hasAccount,
             .target = Route::SplitTunneling},
            {.key = u"local-network-sharing"_s,
             .title = catalog.text(translatable("vpn-settings-view", "Local network sharing")),
             .iconName = u"account-tree"_s,
             .value = onOrOffText(input.settings.allowLan, catalog),
             .target = Route::LocalNetworkSharing},
            {.key = u"auto-connect"_s,
             .title = catalog.text(translatable("", "Auto-connect & Lockdown mode")),
             .iconName = u"power-settings-new"_s,
             .target = Route::AutoConnect}};
}

QList<OverviewRow> toolRows(const Catalog &catalog) {
    return {{.key = u"ping"_s,
             .title = catalog.text(translatable("tools-feature", "Ping")),
             .iconName = u"radar"_s,
             .target = Route::Ping},
            {.key = u"dns-check"_s,
             .title = catalog.text(translatable("tools-feature", "DNS check")),
             .iconName = u"dns"_s,
             .target = Route::DnsCheck}};
}

QList<OverviewRow> applicationRows(const OverviewInput &input, const Catalog &catalog) {
    return {{.key = u"user-interface-settings"_s,
             .title = catalog.text(translatable("settings-view", "User interface settings")),
             .iconName = u"settings"_s,
             .target = Route::UserInterfaceSettings},
            {.key = u"app-info"_s,
             .title = catalog.text(translatable("settings-view", "App info")),
             .iconName = u"info"_s,
             .subtitle = input.hasUpdate
                             ? catalog.text(translatable("settings-view", "Update available"))
                             : input.version,
             .target = Route::AppInfo}};
}

QList<OverviewRow> supportRows(const Catalog &catalog) {
    return {{.key = u"report-a-problem"_s,
             .title = catalog.text(translatable("support-view", "Report a problem")),
             .iconName = u"bug-report"_s,
             .target = QUrl(u"https://github.com/atmosphera-dev/krtek/issues/new"_s)},
            {.key = u"faqs-and-guides"_s,
             .title = catalog.text(translatable("support-view", "FAQs & Guides")),
             .iconName = u"help"_s,
             .target = QUrl(u"https://github.com/atmosphera-dev/krtek/wiki"_s)},
            {.key = u"privacy-policy"_s,
             .title = catalog.text(translatable("", "Privacy policy")),
             .iconName = u"lock"_s,
             .target = Route::PrivacyPolicy}};
}

} // namespace

QList<OverviewRow> overviewRows(OverviewGroup group, const OverviewInput &input,
                                const Catalog &catalog) {
    switch (group) {
    case OverviewGroup::Mullvad:
        return mullvadRows(input, catalog);
    case OverviewGroup::WireGuard:
        return wireGuardRows(input, catalog);
    case OverviewGroup::Vpn:
        return vpnRows(input, catalog);
    case OverviewGroup::Tools:
        return toolRows(catalog);
    case OverviewGroup::Application:
        return applicationRows(input, catalog);
    case OverviewGroup::Support:
        return supportRows(catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

bool quitDisconnects(home::Status mullvad, bool isWireGuardOn) {
    return mullvad != home::Status::Disconnected || isWireGuardOn;
}

bool canQuit(networks::PolicyCondition condition, bool hasService, bool isQuitting) {
    return !isQuitting && (condition != networks::PolicyCondition::Loading || !hasService);
}

} // namespace krtek::settings
