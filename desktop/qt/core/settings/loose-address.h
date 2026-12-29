// SPDX-License-Identifier: GPL-3.0-or-later
// The addresses that the settings of Mullvad take. Looser than the parser of the private networks: zeros in
// front of a number are fine.
#pragma once

#include <QString>

namespace krtek::settings {

// Local: only this computer or its own network can answer there.
enum class AddressKind { Invalid, Public, Local };

AddressKind addressKind(const QString &text);

} // namespace krtek::settings
