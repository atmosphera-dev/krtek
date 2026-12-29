// SPDX-License-Identifier: GPL-3.0-or-later
// What several pages of the settings need.
#pragma once

#include "catalog.h"
#include "settings-state.h"

namespace krtek::settings {

inline const QString daitaName = QStringLiteral("DAITA");

QString onOrOffText(bool on, const Catalog &catalog);

// The choice that the pages show and change. As in the Electron app, a server of the user's own, which
// only the command line can set up, is not shown, and the first change here takes its place.
RelayChoice relayChoiceOf(const RelaySettings &relay);

} // namespace krtek::settings
