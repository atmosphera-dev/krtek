// SPDX-License-Identifier: GPL-3.0-or-later
// The apps of this computer that can be started outside of the tunnel.
#pragma once

#include "desktop/desktop-entry.h"
#include "desktop/icon-finder.h"

#include <QLocale>

namespace krtek::desktop {

// Why starting an app may not keep it out of the tunnel.
enum class AppWarning {
    None,
    MayRunAlready,  // then the one that runs opens another window
    StartsElsewhere // a service of the desktop always opens its windows
};

struct App {
    QString path{}; // of its desktop file, which no two share
    QString name{};
    QString iconPath{};
    // The program and its arguments. Missing if the file has a mistake there.
    std::optional<QStringList> command{};
    AppWarning warning = AppWarning::None;

    bool operator==(const App &) const = default;
};

// By the name of the program.
AppWarning warningFor(const QStringList &command);

// The app of a desktop file, unless it isn't in the menu of these desktops or is Krtek itself.
std::optional<App> appFrom(const QString &path, const QString &language,
                           const QStringList &desktops, const IconFinder &icons);

// Everything in the menu of this desktop, by name. Reads many files, so it can take a while.
QList<App> installedApps(const QString &language);

void sortByName(QList<App> &apps, const QLocale &locale);

// For a file that the user has chosen: what a desktop file starts, or the program itself.
std::optional<QStringList> commandOfFile(const QString &path);

} // namespace krtek::desktop
