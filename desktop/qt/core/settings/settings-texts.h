// SPDX-License-Identifier: GPL-3.0-or-later
// What several pages of the settings need.
#pragma once

#include "catalog.h"
#include "relay-list.h"
#include "settings-state.h"

namespace krtek::settings {

inline const QString daitaName = QStringLiteral("DAITA");

QString onOrOffText(bool on, const Catalog &catalog);

// Without everything that is not a digit, for fields that take a number.
QString digitsOf(const QString &text);

// How the page calls a way around censorship.
QString obfuscationName(ObfuscationMode mode, const Catalog &catalog);

// Whether the app can change which servers are used. Not if it can't read what is stored.
bool canChooseRelays(const RelaySettings &relay);

// The choice that the pages show and change. As in the Electron app, a server of the user's own, which
// only the command line can set up, is not shown, and the first change here takes its place.
RelayChoice relayChoiceOf(const RelaySettings &relay);

} // namespace krtek::settings
