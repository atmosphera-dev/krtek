// SPDX-License-Identifier: GPL-3.0-or-later
// The time that an account still has.
#pragma once

#include "catalog.h"

#include <QDateTime>

namespace krtek {

// From one moment to another in whole units, rounded towards zero. Months and years are counted from
// the start of 1970, like in the Electron app.
struct TimeSpan {
    qint64 milliseconds = 0;

    TimeSpan(const QDateTime &from, const QDateTime &to) : milliseconds(from.msecsTo(to)) {}

    qint64 seconds() const { return milliseconds / 1000; }
    qint64 minutes() const { return seconds() / 60; }
    qint64 hours() const { return minutes() / 60; }
    qint64 days() const { return hours() / 24; }
    int months() const;
    int years() const;
};

bool hasExpired(const QDateTime &expiry, const QDateTime &now);
// Three days or less, but not over yet.
bool isCloseToExpiry(const QDateTime &expiry, const QDateTime &now);

struct TimeTextOptions {
    // "5 days left". Empty when it is over.
    bool left = false;
    // Years and months from the first year and the third month on. Otherwise days up to two years.
    bool months = false;
    bool capital = false;
};

// Empty if one of them is not a date.
QString timeText(const QDateTime &from, const QDateTime &to, const Catalog &catalog,
                 const TimeTextOptions &options = {});

} // namespace krtek
