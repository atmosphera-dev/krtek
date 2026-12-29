// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-language.h"

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

QString withoutCountry(const QString &locale) {
    return locale.section(u'-', 0, 0);
}

// Chinese is written in two ways, and the system may name the place, the script or only the language.
QString chineseFolder(const QString &locale) {
    const QStringList parts = locale.split(u'-').sliced(1);
    const bool traditional =
        parts.contains(u"Hant"_s) ||
        (!parts.contains(u"Hans"_s) &&
         (parts.contains(u"TW"_s) || parts.contains(u"HK"_s) || parts.contains(u"MO"_s)));
    return traditional ? u"zh-TW"_s : u"zh-CN"_s;
}

// The folder with the translations for a language of the system, if there is one.
QString folderFor(const QString &locale, const QStringList &available) {
    const QString language = withoutCountry(locale);
    QStringList candidates{locale, language};
    if (language == u"zh")
        candidates << chineseFolder(locale);
    if (language == u"no")
        candidates << u"nb"_s;
    if (language == QLatin1StringView(sourceLanguage))
        return language;
    for (const auto &candidate : candidates) {
        if (available.contains(candidate))
            return candidate;
    }
    return {};
}

} // namespace

const QList<Language> &languages() {
    static const QList<Language> all{
        {u"da"_s, u"Dansk"_s},      {u"de"_s, u"Deutsch"_s},     {u"en"_s, u"English"_s},
        {u"es"_s, u"Español"_s},    {u"fr"_s, u"Français"_s},    {u"it"_s, u"Italiano"_s},
        {u"nl"_s, u"Nederlands"_s}, {u"nb"_s, u"Norsk"_s},       {u"pl"_s, u"Polski"_s},
        {u"pt"_s, u"Português"_s},  {u"fi"_s, u"Suomi"_s},       {u"sv"_s, u"Svenska"_s},
        {u"tr"_s, u"Türkçe"_s},     {u"ru"_s, u"Русский"_s},     {u"uk"_s, u"Українська"_s},
        {u"th"_s, u"ภาษาไทย"_s},    {u"my"_s, u"မြန်မာဘာသာ"_s},   {u"ko"_s, u"한국어"_s},
        {u"ja"_s, u"日本語"_s},     {u"zh-CN"_s, u"简体中文"_s}, {u"zh-TW"_s, u"繁體中文"_s},
    };
    return all;
}

ChosenLanguage chooseLanguage(const QString &preferred, const QStringList &system,
                              const QStringList &available) {
    const bool followsSystem = preferred == QLatin1StringView(systemLanguage);
    QStringList wanted = followsSystem ? system : QStringList{preferred};
    // What a system without a language has. It is no way to write a date either.
    wanted.removeAll(u"C"_s);
    for (const auto &locale : wanted) {
        const QString folder = folderFor(locale, available);
        if (!folder.isEmpty())
            return {.code = folder, .locale = locale};
    }
    const QString source = QString::fromLatin1(sourceLanguage);
    return {.code = source, .locale = wanted.value(0, source)};
}

} // namespace krtek
