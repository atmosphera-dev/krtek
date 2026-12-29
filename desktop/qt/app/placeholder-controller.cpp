// SPDX-License-Identifier: GPL-3.0-or-later
#include "placeholder-controller.h"

#include "home/home-texts.h"

#include <QMetaEnum>

using namespace Qt::StringLiterals;

namespace krtek::app {

PlaceholderController::PlaceholderController(Session &session, const PageEntry &entry)
    : m_catalog(session.catalog), m_route(entry.route) {
    connect(&session.catalog, &Catalog::languageChanged, this,
            &PlaceholderController::titleChanged);
}

QString PlaceholderController::title() const {
    switch (m_route) {
    case Route::Login:
        return m_catalog.text(translatable("", "Log in"));
    case Route::Settings:
        return m_catalog.text(translatable("", "Settings"));
    case Route::Account:
        return m_catalog.text(translatable("account-view", "Account"));
    case Route::Expired:
        return m_catalog.text(translatable("", "Add time"));
    case Route::ManageDevices:
        return m_catalog.text(translatable("device-management", "Manage devices"));
    case Route::WireGuardSettings:
        return home::wireGuardName;
    case Route::SelectLocation:
        return m_catalog.text(translatable("select-location-nav", "Select location"));
    case Route::ProblemReport:
        return m_catalog.text(translatable("support-view", "Report a problem"));
    case Route::Changelog:
        return m_catalog.text(translatable("changelog-view", "What’s new"));
    case Route::AntiCensorship:
        return m_catalog.text(translatable("anti-censorship-view", "Anti-censorship"));
    case Route::AutoConnect:
        return m_catalog.text(translatable("", "Auto-connect & Lockdown mode"));
    case Route::VpnSettings:
        return m_catalog.text(translatable("settings-view", "Mullvad settings"));
    case Route::DaitaSettings:
        return u"DAITA"_s;
    case Route::MultihopSettings:
        return m_catalog.text(translatable("wireguard-settings-view", "Multihop"));
    case Route::SplitTunneling:
        return home::splitTunnelingName;
    case Route::LocalNetworkSharing:
        return m_catalog.text(translatable("vpn-settings-view", "Local network sharing"));
    case Route::SettingsImport:
        return m_catalog.text(translatable("settings-import", "Server IP override"));
    default:
        return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(m_route)));
    }
}

} // namespace krtek::app
