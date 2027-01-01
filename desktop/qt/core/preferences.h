// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "preferences-file.h"

#include <QObject>
#include <QStringList>

namespace krtek {

// What the user has set in the app itself, not in the service. The file is the one of the Electron
// app, with its keys, so that nobody loses their settings.
struct PreferenceValues {
    // A code of `languages()`, or "system".
    QString preferredLocale = QStringLiteral("system");
    // Connects when the app starts with the system.
    bool autoConnect = false;
    bool enableSystemNotifications = true;
    // The icon in the tray without colors.
    bool monochromaticIcon = false;
    bool startMinimized = false;
    // A window of its own instead of one that is attached to the tray.
    bool unpinnedWindow = true;
    QStringList browsedForSplitTunnelingApplications;
    // The version whose changes the user has seen.
    QString changelogDisplayedForVersion;
    // The version whose notice about an update was closed.
    QString updateDismissedForVersion;
    // Nothing uses it any more. It stays in the file for the Electron app.
    bool animateMap = true;

    friend bool operator==(const PreferenceValues &, const PreferenceValues &) = default;
};

// Missing keys get the default. A value of the wrong type makes all of them unusable, and `problem`
// says which one it was.
PreferenceValues readPreferences(const QJsonObject &contents, QString *problem);
QJsonObject writePreferences(const PreferenceValues &values);

// Whether the app opens its window when it starts. Otherwise it is only in the tray.
bool opensWindowAtStart(const PreferenceValues &values);

class Preferences : public QObject {
    Q_OBJECT

public:
    // Reads the file, or creates it.
    explicit Preferences(const QString &path = preferencesFolder() +
                                               QStringLiteral("/gui_settings.json"),
                         QObject *parent = nullptr);

    const PreferenceValues &values() const { return m_values; }

    // Takes over and saves what `edit` changes, for example
    // `preferences.change([](auto &values) { values.autoConnect = true; })`.
    template <typename Edit> void change(const Edit &edit) {
        PreferenceValues values = m_values;
        edit(values);
        setValues(values);
    }

signals:
    void changed();

private:
    void setValues(const PreferenceValues &values);

    PreferencesFile m_file;
    PreferenceValues m_values;
};

} // namespace krtek
