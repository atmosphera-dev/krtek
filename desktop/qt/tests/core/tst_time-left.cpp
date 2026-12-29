// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/date-helper.spec.ts. The cases about adding to a date test QDateTime here.
#include "time-left.h"

#include "capital-letters.h"

#include <QTest>
#include <QTimeZone>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

QDateTime at(const QString &text) {
    auto date = QDateTime::fromString(text, Qt::ISODate);
    date.setTimeZone(QTimeZone::UTC);
    return date;
}

const Catalog catalog;

} // namespace

class TimeLeftTest : public QObject {
    Q_OBJECT

private slots:
    void countsWholeUnits() {
        const TimeSpan first(at(u"2021-01-14T13:37:10"_s), at(u"2021-02-01T14:40:12"_s));
        QCOMPARE(first.years(), 0);
        QCOMPARE(first.months(), 0);
        QCOMPARE(first.days(), 18);
        QCOMPARE(first.hours(), 18 * 24 + 1);
        QCOMPARE(first.minutes(), first.hours() * 60 + 3);
        QCOMPARE(first.seconds(), first.minutes() * 60 + 2);
        const TimeSpan second(at(u"2021-01-14T13:37:10"_s), at(u"2021-02-14T14:40:12"_s));
        QCOMPARE(second.months(), 1);
        QCOMPARE(second.days(), 31);
        const TimeSpan third(at(u"2021-01-14T13:37:10"_s), at(u"2022-01-14T13:37:09"_s));
        QCOMPARE(third.years(), 0);
        QCOMPARE(third.months(), 11);
        QCOMPARE(third.days(), 364);
        QCOMPARE(third.hours(), 364 * 24 + 23);
    }

    void countsBackwardsTowardsZero() {
        const TimeSpan span(at(u"2021-02-01T14:40:12"_s), at(u"2021-01-14T13:37:10"_s));
        QCOMPARE(span.years(), 0);
        QCOMPARE(span.months(), 0);
        QCOMPARE(span.days(), -18);
        QCOMPARE(span.hours(), -18 * 24 - 1);
        QCOMPARE(span.minutes(), span.hours() * 60 - 3);
        QCOMPARE(span.seconds(), span.minutes() * 60 - 2);
    }

    void tellsMonthsAndYears_data() {
        QTest::addColumn<QString>("end");
        QTest::addColumn<QString>("text");
        QTest::newRow("seconds") << u"2021-01-01T13:37:20"_s << u"less than a day"_s;
        QTest::newRow("a day") << u"2021-01-02T13:37:20"_s << u"1 day"_s;
        QTest::newRow("less than three months") << u"2021-02-25T13:37:20"_s << u"55 days"_s;
        QTest::newRow("three months") << u"2021-04-25T13:37:20"_s << u"3 months"_s;
        QTest::newRow("ten years") << u"2031-04-25T13:37:20"_s << u"10 years"_s;
    }
    void tellsMonthsAndYears() {
        QFETCH(QString, end);
        QFETCH(QString, text);
        const auto start = at(u"2021-01-01T13:37:10"_s);
        QCOMPARE(timeText(start, at(end), catalog, {.months = true}), text);
        QCOMPARE(timeText(start, at(end), catalog, {.left = true, .months = true}),
                 text + u" left"_s);
        QCOMPARE(timeText(at(end), start, catalog, {.left = true, .months = true}), QString());
    }

    void tellsDaysUpToTwoYears_data() {
        QTest::addColumn<QString>("end");
        QTest::addColumn<QString>("text");
        QTest::newRow("nothing") << u"2022-09-01"_s << u"less than a day"_s;
        QTest::newRow("1") << u"2022-09-02"_s << u"1 day"_s;
        QTest::newRow("4") << u"2022-09-05"_s << u"4 days"_s;
        QTest::newRow("29") << u"2022-09-30"_s << u"29 days"_s;
        QTest::newRow("365") << u"2023-09-01"_s << u"365 days"_s;
        QTest::newRow("729") << u"2024-08-30"_s << u"729 days"_s;
        QTest::newRow("730") << u"2024-08-31"_s << u"2 years"_s;
        QTest::newRow("735") << u"2024-09-05"_s << u"2 years"_s;
        QTest::newRow("almost three years") << u"2025-08-31"_s << u"2 years"_s;
        QTest::newRow("three years") << u"2025-09-01"_s << u"3 years"_s;
    }
    void tellsDaysUpToTwoYears() {
        QFETCH(QString, end);
        QTEST(timeText(at(u"2022-09-01T00:00:00"_s), at(end + u"T00:00:00"_s), catalog), "text");
    }

    void saysNothingAboutADateThatIsNone() {
        QCOMPARE(timeText({}, at(u"2022-09-01T00:00:00"_s), catalog), QString());
    }

    void warnsThreeDaysBefore() {
        const auto now = at(u"2022-09-01T12:00:00"_s);
        QVERIFY(hasExpired(now.addSecs(-1), now) && !hasExpired(now, now));
        QVERIFY(isCloseToExpiry(now.addDays(3), now));
        QVERIFY(!isCloseToExpiry(now.addDays(3).addSecs(1), now));
        QVERIFY(!isCloseToExpiry(now.addSecs(-1), now));
    }

    void writesNamesWithCapitals() {
        QCOMPARE(withCapital({}), QString());
        QCOMPARE(withCapital(u"less than a day"_s), u"Less than a day"_s);
        QCOMPARE(deviceNameText(u"happy  mole"_s), u"Happy  Mole"_s);
    }
};

QTEST_APPLESS_MAIN(TimeLeftTest)
#include "tst_time-left.moc"
