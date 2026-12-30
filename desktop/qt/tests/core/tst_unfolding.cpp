// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/unfolding.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::locations;

namespace {

// Sweden with a city that is open, and what is around them.
const QList<LocationRow> rows{
    {.key = u"title"_s, .kind = RowKind::Title},
    {.key = u"de"_s},
    {.key = u"se"_s},
    {.key = u"se-got"_s, .level = 1},
    {.key = u"se-got-1"_s, .level = 2},
    {.key = u"se-got-2"_s, .level = 2},
    {.key = u"se-mma"_s, .level = 1},
    {.key = u"us"_s},
};

QStringList keysOf(const QList<LocationRow> &rows) {
    QStringList keys;
    for (const auto &row : rows)
        keys << row.key;
    return keys;
}

} // namespace

class UnfoldingTest : public QObject {
    Q_OBJECT

private slots:
    void knowsWhatIsInside() {
        QCOMPARE(rowsInside(rows, u"se"_s), (Inside{3, 4}));
        QCOMPARE(rowsInside(rows, u"se-got"_s), (Inside{4, 2}));
        QCOMPARE(rowsInside(rows, u"us"_s), (Inside{8, 0}));
        QCOMPARE(rowsInside(rows, u"gone"_s), Inside());
        // A note below a place is not in it.
        QCOMPARE(rowsInside({{.key = u"a"_s}, {.key = u"n"_s, .kind = RowKind::Note, .level = 1}},
                            u"a"_s),
                 (Inside{1, 0}));
    }

    void showsRowsOneAfterTheOther() {
        QCOMPARE(keysOf(partlyUnfolded(rows, u"se"_s, 0)),
                 (QStringList{u"title"_s, u"de"_s, u"se"_s, u"us"_s}));
        // One and a half of four.
        auto part = partlyUnfolded(rows, u"se"_s, 0.375);
        QCOMPARE(keysOf(part),
                 (QStringList{u"title"_s, u"de"_s, u"se"_s, u"se-got"_s, u"se-got-1"_s, u"us"_s}));
        QCOMPARE(part[3].shownPart, 1.0);
        QCOMPARE(part[4].shownPart, 0.5);
        QVERIFY(part[3].isMoving && part[4].isMoving);
        QVERIFY(!part[2].isMoving && !part[5].isMoving);
        part = partlyUnfolded(rows, u"se"_s, 1);
        QCOMPARE(keysOf(part), keysOf(rows));
        QCOMPARE(part[6].shownPart, 1.0);
        // The place has gone meanwhile.
        QCOMPARE(partlyUnfolded(rows, u"gone"_s, 0.5), rows);
    }
};

QTEST_APPLESS_MAIN(UnfoldingTest)
#include "tst_unfolding.moc"
