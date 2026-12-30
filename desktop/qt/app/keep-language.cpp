// SPDX-License-Identifier: GPL-3.0-or-later
#include "keep-language.h"

#include "fonts.h"

namespace krtek::app {

void keepChosenLanguage(Catalog &catalog, const Preferences &preferences) {
    const auto choose = [&catalog, &preferences] {
        catalog.setLanguage(preferences.values().preferredLocale);
    };
    // First, so that every text that changes finds its letters.
    QObject::connect(&catalog, &Catalog::languageChanged, &catalog,
                     [&catalog] { ui::useLettersOf(catalog.language()); });
    choose();
    QObject::connect(&preferences, &Preferences::changed, &catalog, choose);
}

} // namespace krtek::app
