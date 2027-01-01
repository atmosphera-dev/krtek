// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "version-info.h"

namespace krtek::desktop {

// The page about a newer version. On Linux the app can't install it: its packages are on the releases page.
struct UpdatePage {
    Q_GADGET
    Q_PROPERTY(bool hasUpdate MEMBER hasUpdate)
    Q_PROPERTY(QString versionText MEMBER versionText)
    Q_PROPERTY(QStringList changes MEMBER changes)

public:
    bool hasUpdate = false;
    QString versionText{}; // the new one, or else the one of this app
    QStringList changes{};

    bool operator==(const UpdatePage &) const = default;
};
UpdatePage updatePage(const versions::VersionInfo &info, const QString &current,
                      const Catalog &catalog);

} // namespace krtek::desktop
