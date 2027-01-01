// SPDX-License-Identifier: GPL-3.0-or-later
#include "old-caches.h"

#include <QDir>
#include <QFileInfo>

using namespace Qt::StringLiterals;

namespace krtek {

QStringList removeOldCaches(const QString &folder) {
    QStringList removed;
    for (const auto &name :
         {u"blob_storage"_s, u"Cache"_s, u"Code Cache"_s, u"Crashpad"_s, u"DawnCache"_s,
          u"DawnGraphiteCache"_s, u"DawnWebGPUCache"_s, u"Dictionaries"_s, u"GPUCache"_s,
          u"Local Storage"_s, u"Session Storage"_s, u"Shared Dictionary"_s}) {
        const QFileInfo entry(QDir(folder).filePath(name));
        if (entry.isDir() && !entry.isSymLink() && QDir(entry.filePath()).removeRecursively())
            removed << name;
    }
    return removed;
}

} // namespace krtek
