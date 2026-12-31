// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/problem-report-page.h"

namespace krtek::desktop {

ProblemReportPage problemReportPage(const ProblemReportState &state) {
    return {.canViewLogs = !state.isCollecting, .canUpdate = !state.isInternetBlocked};
}

} // namespace krtek::desktop
