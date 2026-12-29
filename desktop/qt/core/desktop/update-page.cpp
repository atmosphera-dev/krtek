// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/update-page.h"

using namespace Qt::StringLiterals;

namespace krtek::desktop {

UpdatePage updatePage(const versions::VersionInfo &info, const QString &current,
                      const Catalog &catalog) {
    if (const auto &update = info.suggested)
        return {.hasUpdate = true,
                .versionText = catalog.text(translatable("app-upgrade-view", "Version %(version)s"),
                                            {{u"version"_s, update->version}}),
                .changes = update->changelog};
    return {.versionText =
                catalog.text(translatable("app-upgrade-view", "Latest version: %(version)s"),
                             {{u"version"_s, current}})};
}

} // namespace krtek::desktop
