// SPDX-License-Identifier: GPL-3.0-or-later
#include "date-text.h"

#include <QHash>

using namespace Qt::StringLiterals;

namespace krtek {
namespace {

// Qt only has a short and a long date. This is the one between them, with what is before the time, as
// browsers write it. Those that are not here are written like Spanish.
QString datePattern(const Catalog &catalog) {
    static const QHash<QString, QString> patterns{
        {u"da"_s, u"d. MMM yyyy, "_s},
        {u"de"_s, u"dd.MM.yyyy, "_s},
        {u"en"_s, u"MMM d, yyyy, "_s},
        {u"fi"_s, u"d.M.yyyy 'klo' "_s},
        {u"ja"_s, u"yyyy/MM/dd "_s},
        {u"ko"_s, u"yyyy. M. d. "_s},
        {u"my"_s, u"yyyy MMM d "_s},
        {u"nb"_s, u"d. MMM yyyy, "_s},
        {u"pt"_s, u"d 'de' MMM 'de' yyyy, "_s},
        {u"ru"_s, u"d MMM yyyy 'г.', "_s},
        {u"sv"_s, u"d MMM yyyy "_s},
        {u"th"_s, u"d MMM yyyy "_s},
        {u"tr"_s, u"d MMM yyyy "_s},
        {u"uk"_s, u"d MMM yyyy 'р.', "_s},
        {u"zh-CN"_s, u"yyyy年M月d日 "_s},
        {u"zh-TW"_s, u"yyyy年M月d日 "_s},
    };
    const QString daysFirst = u"d MMM yyyy, "_s;
    const bool isAmerican = catalog.locale().territory() == QLocale::UnitedStates;
    if (catalog.language() == u"en" && !isAmerican)
        return daysFirst;
    return patterns.value(catalog.language(), daysFirst);
}

} // namespace

QString dateText(const QDateTime &moment, const Catalog &catalog) {
    const QLocale locale = catalog.locale();
    const QDateTime local = moment.toLocalTime();
    QString pattern = datePattern(catalog);
    // The Buddhist calendar has the same days, but counts the years from an earlier one.
    if (catalog.language() == u"th")
        pattern.replace(u"yyyy"_s, QString::number(local.date().year() + 543));
    const QString text = locale.toString(local.date(), pattern) +
                         locale.toString(local.time(), QLocale::ShortFormat);
    // Not every font has the narrow space.
    return QString(text).replace(QChar(0x202f), QChar::Nbsp);
}

} // namespace krtek
