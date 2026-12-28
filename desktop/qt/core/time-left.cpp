// SPDX-License-Identifier: GPL-3.0-or-later
#include "time-left.h"

#include "capital-letters.h"

#include <QTimeZone>

#include <cstdlib>

namespace krtek {
namespace {

QDate sinceStartOf1970(qint64 milliseconds) {
    return QDateTime::fromMSecsSinceEpoch(std::llabs(milliseconds), QTimeZone::UTC).date();
}

QString plainText(qint64 days, int months, int years, const Catalog &catalog) {
    if (years > 0)
        return catalog.plural(translatablePlural("", "1 year", "%d years"), years);
    if (months > 0)
        return catalog.plural(translatablePlural("", "1 month", "%d months"), months);
    if (days > 0)
        return catalog.plural(translatablePlural("", "1 day", "%d days"), days);
    return catalog.text(translatable("", "less than a day"));
}

QString leftText(qint64 days, int months, int years, const Catalog &catalog) {
    if (years > 0)
        return catalog.plural(translatablePlural("", "1 year left", "%d years left"), years);
    if (months > 0)
        return catalog.plural(translatablePlural("", "1 month left", "%d months left"), months);
    if (days > 0)
        return catalog.plural(translatablePlural("", "1 day left", "%d days left"), days);
    return catalog.text(translatable("", "less than a day left"));
}

} // namespace

int TimeSpan::months() const {
    const int months = sinceStartOf1970(milliseconds).month() - 1;
    return years() * 12 + (milliseconds >= 0 ? months : -months);
}

int TimeSpan::years() const {
    const int years = sinceStartOf1970(milliseconds).year() - 1970;
    return milliseconds >= 0 ? years : -years;
}

bool hasExpired(const QDateTime &expiry, const QDateTime &now) {
    return expiry < now;
}

bool isCloseToExpiry(const QDateTime &expiry, const QDateTime &now) {
    return !hasExpired(expiry, now) && expiry <= now.addDays(3);
}

QString timeText(const QDateTime &from, const QDateTime &to, const Catalog &catalog,
                 const TimeTextOptions &options) {
    const TimeSpan span(from, to);
    if (!from.isValid() || !to.isValid() || (options.left && span.milliseconds <= 0))
        return {};
    constexpr int daysOfTwoYears = 730;
    constexpr int leastMonths = 3;
    const qint64 days = std::llabs(span.days());
    const int months = std::abs(span.months());
    // Zero for a unit that is not used.
    const int shownYears = options.months || days >= daysOfTwoYears ? std::abs(span.years()) : 0;
    const int shownMonths = options.months && months >= leastMonths ? months : 0;
    const QString text = options.left ? leftText(days, shownMonths, shownYears, catalog)
                                      : plainText(days, shownMonths, shownYears, catalog);
    return options.capital ? withCapital(text) : text;
}

} // namespace krtek
