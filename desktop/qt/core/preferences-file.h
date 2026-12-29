// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QJsonObject>
#include <QString>

namespace krtek {

// A small JSON file with settings of the app. Keys that this version doesn't know survive.
class PreferencesFile {
public:
    enum class State { Missing, Unusable, Read };

    explicit PreferencesFile(const QString &path) : m_path(path) {}

    // What the file contains, or nothing. Call `reject` when the values turn out to be wrong.
    State read();
    // The file can't be used. The next `write` keeps it under another name.
    void reject(const QString &reason);
    // Changes the values of these keys, all others stay as they were read.
    bool write(const QJsonObject &changed);

    const QJsonObject &contents() const { return m_contents; }

private:
    bool setAside() const;

    QString m_path;
    QJsonObject m_contents;
    bool m_isUnusable = false;
};

// The folder of the app's settings: ~/.config/Krtek.
QString preferencesFolder();

} // namespace krtek
