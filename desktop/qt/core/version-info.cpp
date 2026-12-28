// SPDX-License-Identifier: GPL-3.0-or-later
#include "version-info.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::versions {
namespace {

// Nothing for an entry that is only for other systems.
std::optional<QString> entryForLinux(const QString &entry) {
    const qsizetype end = entry.startsWith(u'[') ? entry.indexOf(u']') : -1;
    if (end < 0)
        return entry;
    const auto systems = QStringView(entry).sliced(1, end - 1).split(u',');
    const bool isForLinux = std::ranges::any_of(systems, [](QStringView system) {
        return system.trimmed().compare("linux"_L1, Qt::CaseInsensitive) == 0;
    });
    return isForLinux ? std::optional(entry.sliced(end + 1).trimmed()) : std::nullopt;
}

} // namespace

QStringList parseChangelog(const QString &text) {
    QStringList entries;
    for (const QString &line : text.split(u'\n')) {
        const QString trimmed = line.trimmed();
        if (trimmed.isEmpty())
            continue;
        if (const auto entry = entryForLinux(trimmed))
            entries << *entry;
    }
    return entries;
}

} // namespace krtek::versions
