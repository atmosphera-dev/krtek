// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "desktop/log-collector.h"

namespace krtek::app {

// What the user writes about a problem stays until the app ends, also when they leave the page.
struct ProblemReport {
    explicit ProblemReport(const QString &collectProgram) : logs(collectProgram) {}

    QString message;
    desktop::LogCollector logs;
};

} // namespace krtek::app
