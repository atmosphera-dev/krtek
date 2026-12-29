// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "desktop/support-issue.h"

namespace krtek::desktop {

struct ProblemReportState {
    QString message{};
    bool isReviewing = false;
    bool isCollecting = false; // the logs
    QString appVersion{};
    // The dialog about an old version offers the new one, for which the browser needs the internet.
    bool isInternetBlocked = false;
};

struct ProblemReportPage {
    Q_GADGET
    Q_PROPERTY(bool isReviewing MEMBER isReviewing)
    Q_PROPERTY(bool canViewLogs MEMBER canViewLogs)
    Q_PROPERTY(bool canReview MEMBER canReview)
    Q_PROPERTY(QString issueText MEMBER issueText)
    Q_PROPERTY(bool hasToBePasted MEMBER hasToBePasted)
    Q_PROPERTY(bool canUpdate MEMBER canUpdate)

public:
    bool isReviewing = false;
    bool canViewLogs = false;
    bool canReview = false;
    QString issueText{};
    bool hasToBePasted = false;
    bool canUpdate = false;

    bool operator==(const ProblemReportPage &) const = default;
};
ProblemReportPage problemReportPage(const ProblemReportState &state, const Catalog &catalog);

// What the browser and the clipboard get.
SupportIssue issueFor(const ProblemReportState &state, const Catalog &catalog);

} // namespace krtek::desktop
