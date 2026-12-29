// SPDX-License-Identifier: GPL-3.0-or-later
// Why Mullvad blocks the internet, or could not even do that, and what helps on Linux.
#pragma once

#include "catalog.h"
#include "home/notice-content.h"
#include "tunnel-state.h"

namespace krtek::home {

QString tunnelErrorText(const tunnel::ErrorDetails &error, const Catalog &catalog);

// Also names the excluded apps, unless they are what the error is about.
QString tunnelErrorText(const tunnel::ErrorDetails &error, bool hasExcludedApps,
                        const Catalog &catalog);
QString excludedAppsText(const Catalog &catalog);

// Nothing for an error that the user can't do anything about.
std::optional<Troubleshooting> troubleshootingFor(const tunnel::ErrorDetails &error,
                                                  const Catalog &catalog);

} // namespace krtek::home
