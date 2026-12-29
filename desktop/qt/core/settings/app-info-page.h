// SPDX-License-Identifier: GPL-3.0-or-later
// "App info", and the names in the list of languages.
#pragma once

#include "catalog.h"
#include "version-info.h"

namespace krtek::settings {

struct AppInfoInput {
    QString version{};
    bool isConsistent = true;
    bool showBetaReleases = false;
    std::optional<versions::Upgrade> suggested{};
};

struct AppInfoPage {
    Q_GADGET
    Q_PROPERTY(QString version MEMBER version)
    Q_PROPERTY(QString versionProblem MEMBER versionProblem)
    Q_PROPERTY(bool canJoinBeta MEMBER canJoinBeta)
    Q_PROPERTY(bool joinsBeta MEMBER joinsBeta)
    Q_PROPERTY(QString betaHelp MEMBER betaHelp)
    Q_PROPERTY(QString update MEMBER update)

public:
    QString version{};
    // The service is of another one.
    QString versionProblem{};
    bool canJoinBeta = true;
    bool joinsBeta = false;
    QString betaHelp{};
    QString update{}; // the version of it, or empty

    bool operator==(const AppInfoPage &) const = default;
};

AppInfoPage appInfoPage(const AppInfoInput &input, const Catalog &catalog);

// The first choice of the list, and then every language by its own name.
QStringList languageNames(const Catalog &catalog);
// The position of the setting in that list, or -1.
int languagePosition(const QString &preferred);
// The setting for a position.
QString languageAt(int position);

} // namespace krtek::settings
