// SPDX-License-Identifier: GPL-3.0-or-later
#include "autostart-file.h"

#include "app-info.h"
#include "desktop/desktop-entry.h"

#include <QDir>
#include <QFileInfo>
#include <QLoggingCategory>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

Q_LOGGING_CATEGORY(log, "krtek.autostart")

const QString fileName = QString::fromLatin1(appId) + u".desktop"_s;

QString linkPath() {
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) +
           u"/autostart/"_s + fileName;
}

// Of the installed app, or empty.
QString desktopFile() {
    for (const auto &path : desktop::findDesktopFiles(desktop::dataFolders())) {
        if (QFileInfo(path).fileName() == fileName)
            return path;
    }
    return {};
}

} // namespace

bool AutostartFile::isOn() const {
    return QFileInfo::exists(linkPath());
}

void AutostartFile::setOn(bool on) {
    if (on == isOn())
        return;
    const QString link = linkPath();
    if (on ? createLink(link) : QFile::remove(link))
        emit changed();
    else
        qCWarning(log) << "The start with the system could not be"
                       << (on ? "turned on" : "turned off");
}

bool AutostartFile::createLink(const QString &link) {
    const QString target = desktopFile();
    if (target.isEmpty()) {
        qCWarning(log).noquote() << "There is no" << fileName;
        return false;
    }
    // One that leads nowhere is of no use to anybody.
    if (QFileInfo(link).isSymLink())
        QFile::remove(link);
    return QDir().mkpath(QFileInfo(link).path()) && QFile::link(target, link);
}

} // namespace krtek::app
