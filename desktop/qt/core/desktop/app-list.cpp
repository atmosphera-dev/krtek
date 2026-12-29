// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/app-list.h"

#include "app-info.h"

#include <QCollator>
#include <QFileInfo>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::desktop {

namespace {

std::optional<QStringList> commandOf(const DesktopEntry &entry, const QString &path) {
    if (!entry.exec)
        return {};
    return splitExec(*entry.exec, {.name = entry.name, .icon = entry.icon, .path = path});
}

} // namespace

AppWarning warningFor(const QStringList &command) {
    static const QStringList mayRunAlready{
        u"brave-browser-stable"_s, u"chromium-browser"_s, u"firefox"_s, u"firefox-esr"_s,
        u"google-chrome-stable"_s, u"mate-terminal"_s,    u"opera"_s,   u"xfce4-terminal"_s};
    const QString program = QFileInfo(command.value(0)).fileName();
    if (mayRunAlready.contains(program))
        return AppWarning::MayRunAlready;
    return program == u"gnome-terminal" ? AppWarning::StartsElsewhere : AppWarning::None;
}

std::optional<App> appFrom(const QString &path, const QString &language,
                           const QStringList &desktops, const IconFinder &icons) {
    const auto entry = readDesktopEntry(path, language);
    if (!entry || !isInMenu(*entry, desktops) || entry->name == productName())
        return {};
    const auto command = commandOf(*entry, path);
    return App{.path = path,
               .name = entry->name,
               .iconPath = icons.find(entry->icon),
               .command = command,
               .warning = warningFor(command.value_or(QStringList()))};
}

QList<App> installedApps(const QString &language) {
    const auto folders = dataFolders();
    const IconFinder icons(iconFolders(qEnvironmentVariable("HOME"), folders), chosenIconTheme());
    const auto desktops = currentDesktops();
    QList<App> apps;
    for (const auto &path : findDesktopFiles(folders)) {
        if (const auto app = appFrom(path, language, desktops, icons))
            apps << *app;
    }
    sortByName(apps, QLocale(language));
    return apps;
}

void sortByName(QList<App> &apps, const QLocale &locale) {
    const QCollator order(locale);
    std::ranges::stable_sort(
        apps, [&order](const App &a, const App &b) { return order.compare(a.name, b.name) < 0; });
}

std::optional<QStringList> commandOfFile(const QString &path) {
    if (!path.endsWith(u".desktop"))
        return QStringList{path};
    const auto entry = readDesktopEntry(path);
    return entry ? commandOf(*entry, path) : std::nullopt;
}

} // namespace krtek::desktop
