// SPDX-License-Identifier: GPL-3.0-or-later
#include "update-controller.h"

#include "home/app-notices.h"

namespace krtek::app {

UpdateController::UpdateController(Session &session) : m_session(session) {
    connect(&session.versions, &Versions::changed, this, &UpdateController::changed);
    connect(&session.catalog, &Catalog::languageChanged, this, &UpdateController::changed);
}

desktop::UpdatePage UpdateController::state() const {
    const auto &versions = m_session.versions;
    return desktop::updatePage(versions.info(), versions.current(), m_session.catalog);
}

void UpdateController::openReleases() {
    m_session.links.open(QUrl(home::downloadPage));
}

} // namespace krtek::app
