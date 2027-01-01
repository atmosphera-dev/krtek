// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/icon-finder.h"

#include <QDir>
#include <QFileInfo>
#include <QProcess>
#include <QRegularExpression>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::desktop {
namespace {

QStringList foldersIn(const QString &folder) {
    return QDir(folder).entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
}

// Those of `first` that are there, and then the others.
QStringList withFirst(const QStringList &first, const QStringList &names) {
    QStringList sorted = first + names;
    sorted.removeIf([&names](const QString &name) { return !names.contains(name); });
    sorted.removeDuplicates();
    return sorted;
}

// The folders of a theme for sizes, those that fit best first.
QStringList sizesIn(const QString &theme) {
    static const QRegularExpression size(u"^(\\d+)x\\d+(@2x)?$"_s);
    static const QStringList best{u"scalable"_s,   u"256x256"_s,    u"512x512"_s,
                                  u"256x256@2x"_s, u"128x128@2x"_s, u"128x128"_s};
    const auto pixels = [](const QString &name) { return size.match(name).captured(1).toInt(); };
    QStringList names = foldersIn(theme);
    names.removeIf(
        [](const QString &name) { return !best.contains(name) && !size.match(name).hasMatch(); });
    std::ranges::stable_sort(names, std::ranges::greater(), pixels);
    return withFirst(best, names);
}

} // namespace

QStringList iconFolders(const QString &home, const QStringList &dataFolders) {
    QStringList folders;
    if (!home.isEmpty())
        folders << home + u"/.icons"_s;
    for (const auto &folder : dataFolders)
        folders << QDir(folder).filePath(u"icons"_s);
    return folders << u"/usr/share/pixmaps"_s;
}

QString chosenIconTheme(const QString &program) {
    QProcess process;
    process.start(program, {u"get"_s, u"org.gnome.desktop.interface"_s, u"icon-theme"_s},
                  QProcess::ReadOnly);
    // Without an answer there is still the theme that every desktop has.
    if (!process.waitForFinished(5000) || process.exitCode() != 0)
        return {};
    const QString answer = QString::fromUtf8(process.readAllStandardOutput()).trimmed();
    const bool isQuoted = answer.size() > 1 && answer.startsWith(u'\'') && answer.endsWith(u'\'');
    return isQuoted ? answer.sliced(1, answer.size() - 2) : answer;
}

IconFinder::IconFinder(const QStringList &iconFolders, const QString &theme) {
    for (const auto &folder : iconFolders) {
        m_folders << folder;
        for (const auto &name : withFirst({theme, u"hicolor"_s}, foldersIn(folder))) {
            const QString inTheme = QDir(folder).filePath(name);
            m_folders << inTheme;
            for (const auto &size : sizesIn(inTheme)) {
                const QString ofSize = QDir(inTheme).filePath(size);
                m_folders << ofSize;
                for (const auto &category : foldersIn(ofSize))
                    m_folders << QDir(ofSize).filePath(category);
            }
        }
    }
}

QString IconFinder::find(const QString &icon) const {
    if (QDir::isAbsolutePath(icon))
        return QFileInfo(icon).isFile() ? icon : QString();
    if (icon.isEmpty() || icon.contains(u'/'))
        return {};
    for (const auto &folder : m_folders) {
        for (const auto &ending : {u".svg"_s, u".png"_s}) {
            const QString path = QDir(folder).filePath(icon + ending);
            if (QFileInfo(path).isFile())
                return path;
        }
    }
    return {};
}

} // namespace krtek::desktop
