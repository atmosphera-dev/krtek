// SPDX-License-Identifier: GPL-3.0-or-later
#include "interface-controller.h"

#include "settings/app-info-page.h"

namespace krtek::app {

InterfaceController::InterfaceController(Session &session) : m_session(session) {
    connect(&session.preferences, &Preferences::changed, this, &InterfaceController::changed);
    connect(&session.catalog, &Catalog::languageChanged, this, &InterfaceController::changed);
}

QStringList InterfaceController::languages() const {
    return settings::languageNames(m_session.catalog);
}

int InterfaceController::language() const {
    return settings::languagePosition(values().preferredLocale);
}

void InterfaceController::setNotifies(bool on) {
    m_session.preferences.change([on](auto &values) { values.enableSystemNotifications = on; });
}

void InterfaceController::setPlainIcon(bool on) {
    m_session.preferences.change([on](auto &values) { values.monochromaticIcon = on; });
}

void InterfaceController::setStartsMinimized(bool on) {
    m_session.preferences.change([on](auto &values) { values.startMinimized = on; });
}

void InterfaceController::chooseLanguage(int position) {
    m_session.preferences.change(
        [position](auto &values) { values.preferredLocale = settings::languageAt(position); });
}

} // namespace krtek::app
