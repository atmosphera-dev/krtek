// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace krtek::ui {

// Makes the fonts of the package known, and what fills their gaps. Has to come before any text.
void installFonts();

// The same Chinese letter looks different in Japanese, Korean and both ways to write Chinese. Qt takes the form
// of the system's language, and not that of the app. Comes before the texts change to this language.
void useLettersOf(const QString &language);

} // namespace krtek::ui
