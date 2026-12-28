// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QString>
#include <QStringList>

namespace krtek {

// The setting that follows the language of the system.
inline constexpr auto systemLanguage = "system";
// The language that the texts are written in. It has no file.
inline constexpr auto sourceLanguage = "en";

struct Language {
    QString code;
    // In the language itself.
    QString name;

    friend bool operator==(const Language &, const Language &) = default;
};

// Those that can be chosen, in the order of the list.
const QList<Language> &languages();

struct ChosenLanguage {
    // The folder of the translations, or `sourceLanguage`.
    QString code;
    // For dates and numbers. It can have a country, or be a language without a translation.
    QString locale;

    friend bool operator==(const ChosenLanguage &, const ChosenLanguage &) = default;
};

// `preferred` is the setting. `system` are the languages of the system, best first, and `available`
// the folders with translations. A language with a country falls back to the one without.
ChosenLanguage chooseLanguage(const QString &preferred, const QStringList &system,
                              const QStringList &available);

} // namespace krtek
