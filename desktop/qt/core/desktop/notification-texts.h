// SPDX-License-Identifier: GPL-3.0-or-later
// What the app tells while its window is closed. Each function gives nothing if there is nothing to say.
#pragma once

#include "catalog.h"
#include "desktop/notification.h"
#include "private-networks/types.h"
#include "tunnel-state.h"
#include "version-info.h"

#include <QDateTime>

namespace krtek::desktop {

// Also nothing while lockdown mode blocks: the user has asked for that. `blocks`: what should be blocked
// is. If not, the state can't tell, and there is another notification about it.
std::optional<Notification> tunnelNotification(const tunnel::State &state, bool hasExcludedApps,
                                               bool blocks, const Catalog &catalog);

Notification contactLostNotification(const Catalog &catalog);
Notification unprotectedNotification(const Catalog &catalog);
Notification tableNotification(networks::MullvadTableProblem problem, const Catalog &catalog);
Notification outOfSyncNotification(const Catalog &catalog);
Notification timeOverNotification(const Catalog &catalog);
Notification timeNotification(const QDateTime &expiry, const QDateTime &now,
                              const Catalog &catalog);

// `consistent`: the app and the service have the same version. If not, that comes first.
std::optional<Notification> versionNotification(const versions::VersionInfo &info, bool consistent,
                                                const Catalog &catalog);

} // namespace krtek::desktop
