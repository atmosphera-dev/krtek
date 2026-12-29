// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "preferences.h"

namespace krtek::app {

// The catalog has the language of the settings from now on, also when the user chooses another one.
void keepChosenLanguage(Catalog &catalog, const Preferences &preferences);

} // namespace krtek::app
