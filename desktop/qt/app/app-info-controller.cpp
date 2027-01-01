// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-info-controller.h"

#include "home/app-notices.h"

namespace krtek::app {

AppInfoController::AppInfoController(Session &session) : m_session(session) {
    connect(&session.versions, &Versions::changed, this, &AppInfoController::update);
    connect(&session.service, &service::ServiceState::settingsChanged, this,
            &AppInfoController::update);
    connect(&session.catalog, &Catalog::languageChanged, this, &AppInfoController::update);
    update();
}

void AppInfoController::openChanges() {
    m_session.navigation.push(Route::Changelog);
}

void AppInfoController::openUpdate() {
    m_session.links.open(QUrl(home::downloadPage));
}

void AppInfoController::update() {
    const auto &versions = m_session.versions;
    m_state =
        settings::appInfoPage({.version = versions.current(),
                               .isConsistent = versions.isConsistent(),
                               .showBetaReleases = m_session.service.settings().showBetaReleases,
                               .suggested = versions.info().suggested},
                              m_session.catalog);
    emit changed();
}

} // namespace krtek::app
