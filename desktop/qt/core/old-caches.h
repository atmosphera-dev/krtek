// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>

namespace krtek {

// Deletes what the Electron app kept for its browser in the folder of the app's settings, and returns the
// names of what is gone. Files and links stay, and everything with another name.
QStringList removeOldCaches(const QString &folder);

} // namespace krtek
