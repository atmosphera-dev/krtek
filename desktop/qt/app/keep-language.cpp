// SPDX-License-Identifier: GPL-3.0-or-later
#include "keep-language.h"

namespace krtek::app {

void keepChosenLanguage(Catalog &catalog, const Preferences &preferences) {
    const auto choose = [&catalog, &preferences] {
        catalog.setLanguage(preferences.values().preferredLocale);
    };
    choose();
    QObject::connect(&preferences, &Preferences::changed, &catalog, choose);
}

} // namespace krtek::app
