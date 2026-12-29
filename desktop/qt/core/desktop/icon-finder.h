// SPDX-License-Identifier: GPL-3.0-or-later
// The pictures of apps, which the desktop has in many sizes and themes:
// https://specifications.freedesktop.org/icon-theme-spec/latest/
#pragma once

#include <QStringList>

namespace krtek::desktop {

// Where icons can be, in the order of the desktop. `dataFolders` are those of `dataFolders()`.
QStringList iconFolders(const QString &home, const QStringList &dataFolders);

// The theme that the user has chosen, or empty. Asks a program, so it can take a while.
QString chosenIconTheme(const QString &program = QStringLiteral("gsettings"));

class IconFinder {
public:
    IconFinder(const QStringList &iconFolders, const QString &theme);

    // The file for the icon of a desktop entry, a name or a path. Empty if there is none.
    QString find(const QString &icon) const;

private:
    // The best one first: the chosen theme, large before small.
    QStringList m_folders;
};

} // namespace krtek::desktop
