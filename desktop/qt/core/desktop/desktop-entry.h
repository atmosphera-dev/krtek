// SPDX-License-Identifier: GPL-3.0-or-later
// The files with which apps introduce themselves to the desktop:
// https://specifications.freedesktop.org/desktop-entry-spec/latest/
#pragma once

#include <QStringList>

#include <optional>

namespace krtek::desktop {

struct DesktopEntry {
    QString name;
    QString type;
    // A name in the theme or a path. Can be empty.
    QString icon;
    std::optional<QString> exec;
    bool isHidden = false;
    bool isInTerminal = false;
    // Only in these desktops, if there are any, and not in those.
    std::optional<QStringList> onlyShowIn;
    QStringList notShowIn;
};

// Missing without a name or a type. The name is the one in `language` if the file has exactly that.
std::optional<DesktopEntry> parseDesktopEntry(const QByteArray &contents, const QString &language);
std::optional<DesktopEntry> readDesktopEntry(const QString &path, const QString &language = {});

// Where a program looks for data, in the order of the desktop's variables: that of the user first.
QStringList dataFolders();
// The paths of all files `<name>.desktop` in the folders for apps, also deeper ones. If two have the
// same id, the first one counts.
QStringList findDesktopFiles(const QStringList &dataFolders);

// Whether the user can start it from the menu of this desktop. `desktops` are its names.
bool isInMenu(const DesktopEntry &entry, const QStringList &desktops);
// Of the desktop that runs now.
QStringList currentDesktops();

// What the placeholders in a command stand for.
struct EntryValues {
    QString name{};
    QString icon{};
    QString path{}; // of the desktop file
};

// The program and its arguments, without the placeholders for files. Missing if a quote has no end or
// nothing is left.
std::optional<QStringList> splitExec(const QString &exec, const EntryValues &entry = {});

} // namespace krtek::desktop
