// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/app-info-page.h"

#include "catalog-language.h"

using namespace Qt::StringLiterals;

namespace krtek::settings {

AppInfoPage appInfoPage(const AppInfoInput &input, const Catalog &catalog) {
    const bool isBeta = versions::isBeta(input.version);
    return {
        .version = input.version,
        .versionProblem =
            input.isConsistent
                ? QString()
                : catalog.text(translatable("app-info-view",
                                            "App is out of sync. Please quit and restart.")),
        .canJoinBeta = !isBeta,
        .joinsBeta = input.showBetaReleases,
        .betaHelp =
            isBeta ? catalog.text(translatable(
                         "app-info-view", "This option is unavailable while using a beta version."))
                   : catalog.text(translatable("app-info-view",
                                               "Enable to get notified when new beta versions "
                                               "of the app are released.")),
        .update = input.suggested ? input.suggested->version : QString()};
}

QStringList languageNames(const Catalog &catalog) {
    QStringList names{catalog.text(translatable("", "System default"))};
    for (const auto &language : languages())
        names << language.name;
    return names;
}

int languagePosition(const QString &preferred) {
    if (preferred == QLatin1StringView(systemLanguage))
        return 0;
    for (int i = 0; i < languages().size(); ++i) {
        if (languages()[i].code == preferred)
            return i + 1;
    }
    return -1;
}

QString languageAt(int position) {
    return position > 0 ? languages().at(position - 1).code : QString::fromLatin1(systemLanguage);
}

} // namespace krtek::settings
