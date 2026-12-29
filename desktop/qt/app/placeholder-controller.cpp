// SPDX-License-Identifier: GPL-3.0-or-later
#include "placeholder-controller.h"

#include "home/home-texts.h"

#include <QMetaEnum>

namespace krtek::app {

PlaceholderController::PlaceholderController(Session &session, const PageEntry &entry)
    : m_catalog(session.catalog), m_route(entry.route) {
    connect(&session.catalog, &Catalog::languageChanged, this,
            &PlaceholderController::titleChanged);
}

QString PlaceholderController::title() const {
    switch (m_route) {
    case Route::WireGuardSettings:
        return home::wireGuardName;
    case Route::SelectLocation:
        return m_catalog.text(translatable("select-location-nav", "Select location"));
    case Route::ProblemReport:
        return m_catalog.text(translatable("support-view", "Report a problem"));
    case Route::SplitTunneling:
        return home::splitTunnelingName;
    case Route::LocalNetworkSharing:
        return m_catalog.text(translatable("vpn-settings-view", "Local network sharing"));
    default:
        return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(m_route)));
    }
}

} // namespace krtek::app
