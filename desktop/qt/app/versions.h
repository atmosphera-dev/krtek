// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "preferences.h"
#include "service-state.h"

namespace krtek::app {

// The version of the app, the one of the service, and newer ones.
class Versions : public QObject {
    Q_OBJECT

public:
    Versions(service::ServiceState &service, Preferences &preferences, QObject *parent = nullptr);

    QString current() const;
    // The service is of the same version. Also true as long as nobody knows.
    bool isConsistent() const;
    const versions::VersionInfo &info() const { return m_service.versionInfo(); }
    QString dismissedUpdate() const;

    // What is new in this version, and whether the user has not seen it.
    const QStringList &changelog() const { return m_changelog; }
    bool hasUnseenChanges() const;
    void markChangesSeen();
    void dismissUpdate();

signals:
    void changed();

private:
    void onSettingsChanged(const settings::Settings &before);

    service::ServiceState &m_service;
    Preferences &m_preferences;
    const QStringList m_changelog;
};

} // namespace krtek::app
