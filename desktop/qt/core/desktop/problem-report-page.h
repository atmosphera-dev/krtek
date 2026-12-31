// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QUrl>

namespace krtek::desktop {

// Problems are reported as public issues on GitHub. The app fills in nothing and sends nothing.
inline const QUrl issuesPage(QStringLiteral("https://github.com/atmosphera-dev/krtek/issues"));

struct ProblemReportState {
    bool isCollecting = false; // the logs
    // The dialog about an old version offers the new one, for which the browser needs the internet.
    bool isInternetBlocked = false;
};

struct ProblemReportPage {
    Q_GADGET
    Q_PROPERTY(bool canViewLogs MEMBER canViewLogs)
    Q_PROPERTY(bool canUpdate MEMBER canUpdate)

public:
    bool canViewLogs = false;
    bool canUpdate = false;

    bool operator==(const ProblemReportPage &) const = default;
};
ProblemReportPage problemReportPage(const ProblemReportState &state);

} // namespace krtek::desktop
