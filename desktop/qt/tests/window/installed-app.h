// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-info.h"

#include <QDir>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>

// Krtek as if a package had installed it, so that it can start with the system. That is off again after it.
class InstalledApp {
public:
    InstalledApp() {
        const QDir applications(m_folder.filePath(QStringLiteral("applications")));
        QFile file(applications.filePath(fileName()));
        if (!QDir().mkpath(applications.path()) || !file.open(QFile::WriteOnly))
            qFatal("The app can't be installed for a test");
        qputenv("XDG_DATA_DIRS", QFile::encodeName(m_folder.path()));
    }
    ~InstalledApp() {
        QFile::remove(link());
        qputenv("XDG_DATA_DIRS", m_before);
    }
    Q_DISABLE_COPY_MOVE(InstalledApp)

    // Whether the desktop would start it.
    bool startsWithTheSystem() const { return QFileInfo::exists(link()); }

private:
    static QString fileName() {
        return QString::fromLatin1(krtek::appId) + QStringLiteral(".desktop");
    }
    static QString link() {
        return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) +
               QStringLiteral("/autostart/") + fileName();
    }

    const QTemporaryDir m_folder;
    const QByteArray m_before = qgetenv("XDG_DATA_DIRS");
};
