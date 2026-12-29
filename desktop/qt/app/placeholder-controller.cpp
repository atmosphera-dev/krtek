// SPDX-License-Identifier: GPL-3.0-or-later
#include "placeholder-controller.h"

#include <QMetaEnum>

namespace krtek::app {

PlaceholderController::PlaceholderController(Session &session, const PageEntry &entry)
    : m_catalog(session.catalog), m_route(entry.route) {
    connect(&session.catalog, &Catalog::languageChanged, this,
            &PlaceholderController::titleChanged);
}

QString PlaceholderController::title() const {
    switch (m_route) {
    case Route::SelectLocation:
        return m_catalog.text(translatable("select-location-nav", "Select location"));
    default:
        return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(m_route)));
    }
}

} // namespace krtek::app
