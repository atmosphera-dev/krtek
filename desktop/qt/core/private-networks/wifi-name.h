// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/types.h"

#include <QByteArray>

namespace krtek::networks {

// Nothing for what can't be the name of a network: it has 1 to 32 bytes.
std::optional<WifiName> wifiNameFromBytes(const QByteArray &bytes);
std::optional<WifiName> wifiNameFromHex(const QString &text);
// The exact text that the user typed, spaces included. Nothing for half a character.
std::optional<WifiName> wifiNameFromText(const QString &text);

QByteArray wifiNameBytes(const WifiName &name);

// What to show for a name: its text, or the hex bytes when it isn't text. Control and direction
// characters are replaced, so that a network can't disguise itself or break a row.
QString wifiNameText(const WifiName &name);

// The text of a name if typing that text gives exactly the same name.
std::optional<QString> wifiNameExactText(const WifiName &name);

} // namespace krtek::networks
