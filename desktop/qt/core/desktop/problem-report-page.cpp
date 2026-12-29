// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/problem-report-page.h"

namespace krtek::desktop {

ProblemReportPage problemReportPage(const ProblemReportState &state, const Catalog &catalog) {
    const auto issue = issueFor(state, catalog);
    return {.isReviewing = state.isReviewing,
            .canViewLogs = !state.isCollecting,
            .canReview = !state.isCollecting && !state.message.trimmed().isEmpty(),
            .issueText = issue.body,
            .hasToBePasted = !issue.filledIn,
            .canUpdate = !state.isInternetBlocked};
}

SupportIssue issueFor(const ProblemReportState &state, const Catalog &catalog) {
    return supportIssue(catalog.text(translatable("support-view", "Report a problem")),
                        state.message, state.appVersion);
}

} // namespace krtek::desktop
