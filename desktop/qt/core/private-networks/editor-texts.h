// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "private-networks/policy-rules.h"

namespace krtek::networks {

QString problemText(EditorProblem problem, const Catalog &catalog);
// Empty without a problem.
QString problemText(const MaybeProblem &problem, const Catalog &catalog);

// Why the settings can't be edited, or empty when they can.
QString policyConditionText(PolicyCondition condition, const Catalog &catalog);

} // namespace krtek::networks
