// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace krtek {

// Names the desktop file, the D-Bus service and the icon.
inline constexpr auto appId = "io.github.alexindigo.krtek";

// The same in every language.
QString productName();
QString productVersion();

} // namespace krtek
