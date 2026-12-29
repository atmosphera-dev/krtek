// SPDX-License-Identifier: GPL-3.0-or-later
#include "versions.h"

#include <QFile>

using namespace Qt::StringLiterals;

namespace krtek::app {

QString Versions::writtenChanges() {
    QFile file(u":/krtek/changes.txt"_s);
    if (!file.open(QFile::ReadOnly))
        qFatal("The changes are missing in the program");
    return QString::fromUtf8(file.readAll());
}

Versions::Versions(service::ServiceState &service, Preferences &preferences, const QString &version,
                   const QString &changes, QObject *parent)
    : QObject(parent), m_service(service), m_preferences(preferences),
      m_current(versions::shownVersion(version)), m_changelog(versions::parseChangelog(changes)) {
    connect(&service, &service::ServiceState::versionInfoChanged, this, &Versions::changed);
    connect(&service, &service::ServiceState::contactChanged, this, &Versions::changed);
    connect(&service, &service::ServiceState::settingsChanged, this, &Versions::onSettingsChanged);
    connect(&preferences, &Preferences::changed, this, &Versions::changed);
}

bool Versions::isConsistent() const {
    return versions::fitTogether(current(), m_service.serviceVersion());
}

QString Versions::dismissedUpdate() const {
    return m_preferences.values().updateDismissedForVersion;
}

bool Versions::hasUnseenChanges() const {
    return !m_changelog.isEmpty() &&
           m_preferences.values().changelogDisplayedForVersion != current();
}

void Versions::markChangesSeen() {
    m_preferences.change([this](auto &values) { values.changelogDisplayedForVersion = current(); });
}

void Versions::dismissUpdate() {
    if (const auto &suggested = info().suggested)
        m_preferences.change(
            [&](auto &values) { values.updateDismissedForVersion = suggested->version; });
}

// The service suggests beta versions only with this setting. While everything is read after a connect,
// the version info is read anyway.
void Versions::onSettingsChanged(const settings::Settings &before) {
    if (m_service.contact() == service::ServiceState::Contact::Connected &&
        before.showBetaReleases != m_service.settings().showBetaReleases)
        m_service.readVersionInfo();
}

} // namespace krtek::app
