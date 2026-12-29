// SPDX-License-Identifier: GPL-3.0-or-later
#include "field-rows.h"

#include <QAbstractItemModelTester>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

class FieldRowsTest : public QObject {
    Q_OBJECT

private slots:
    // The cases of drafts.spec.ts and shared-pieces.spec.ts.
    void keepsTheOtherRowsInPlaceWhenAListIsPasted() {
        const auto first = createRow();
        const auto last = createRow(u"10.0.0.0/24"_s);
        const auto rows = replaceRow({first, last}, first.id,
                                     splitRanges(u"192.168.1.0/24, bad\n172.16.4.0/24"_s));
        QCOMPARE(rowTexts(rows), QStringList({u"192.168.1.0/24"_s, u"bad"_s, u"172.16.4.0/24"_s,
                                              u"10.0.0.0/24"_s}));
        QCOMPARE(rows[0].id, first.id);
        QCOMPARE(rows[3], last);
        QCOMPARE(splitRanges(u" 10.0.0.0/8 "_s), QStringList{u" 10.0.0.0/8 "_s});
    }

    void keepsLineBreaksAndReplacesWhatIsSelected() {
        QCOMPARE(textAfterPaste(u""_s, u"10.0.0.0/8\r\n192.168.1.0/24\n"_s, 0, 0),
                 u"10.0.0.0/8\n192.168.1.0/24"_s);
        QCOMPARE(textAfterPaste(u"abcd"_s, u"X\nY"_s, 1, 3), u"aX\nYd"_s);
        QCOMPARE(textAfterPaste(u"ab"_s, u"X"_s, 2, 2), u"abX"_s);
    }

    void thereIsAlwaysAFieldToTypeIn() {
        FieldRows rows;
        const QAbstractItemModelTester tester(&rows);
        QCOMPARE(rows.rowCount(), 1);
        QCOMPARE(text(rows, 0), u""_s);
        QVERIFY(!removable(rows, 0));
        rows.setTexts({});
        QCOMPARE(rows.rowCount(), 1);
        QVERIFY(rows.texts().isEmpty());
    }

    void addsOnlyBehindGoodTexts() {
        FieldRows rows;
        rows.setDescribe([](const QString &text) {
            return FieldNote{text == u"bad" ? u"This is bad"_s : QString(), u"Hint"_s};
        });
        const QSignalSpy edited(&rows, &FieldRows::edited);
        QVERIFY(!rows.canAdd());
        rows.add();
        QCOMPARE(rows.rowCount(), 1);
        rows.edit(0, u"bad"_s);
        QVERIFY(!rows.canAdd());
        QCOMPARE(rows.data(rows.index(0), FieldRows::ProblemRole), u"This is bad"_s);
        QCOMPARE(rows.data(rows.index(0), FieldRows::HintRole), u"Hint"_s);
        rows.edit(0, u"good"_s);
        QVERIFY(rows.canAdd());
        QCOMPARE(edited.size(), 2);
        rows.edit(0, u"good"_s);
        QCOMPARE(edited.size(), 2);
    }

    void aNewRowGetsTheFocus() {
        FieldRows rows;
        const QAbstractItemModelTester tester(&rows);
        const QSignalSpy focus(&rows, &FieldRows::focusRequested);
        rows.setTexts({u"a"_s});
        QVERIFY(focus.isEmpty());
        rows.add();
        QCOMPARE(rows.rowCount(), 2);
        QCOMPARE(focus.last().value(0), 1);
    }

    void theNeighbourOfARemovedRowGetsTheFocus() {
        FieldRows rows;
        const QAbstractItemModelTester tester(&rows);
        const QSignalSpy focus(&rows, &FieldRows::focusRequested);
        rows.setTexts({u"a"_s, u"b"_s, u"c"_s});
        rows.remove(1);
        QCOMPARE(rows.texts(), QStringList({u"a"_s, u"c"_s}));
        QCOMPARE(focus.last().value(0), 1);
        rows.remove(1);
        QCOMPARE(focus.last().value(0), 0);
        // The last one stays as an empty field.
        rows.remove(0);
        QCOMPARE(rows.rowCount(), 1);
        QCOMPARE(text(rows, 0), u""_s);
        QCOMPARE(focus.last().value(0), 0);
        rows.remove(0);
        QCOMPARE(focus.size(), 3);
    }

    void aPastedListGetsAFieldForEach() {
        FieldRows rows;
        const QAbstractItemModelTester tester(&rows);
        const QSignalSpy focus(&rows, &FieldRows::focusRequested);
        const QSignalSpy inserted(&rows, &FieldRows::rowsInserted);
        rows.setSplit(splitRanges);
        rows.setTexts({u"1"_s, u"9"_s});
        rows.paste(0, u"2\r\n3\n"_s, 1, 1);
        QCOMPARE(rows.texts(), QStringList({u"12"_s, u"3"_s, u"9"_s}));
        QCOMPARE(focus.last().value(0), 1);
        // The other fields stay the same objects.
        QCOMPARE(inserted.size(), 1);
        QCOMPARE(inserted.last().value(1), 1);
    }

private:
    static QString text(const FieldRows &rows, int position) {
        return rows.data(rows.index(position), FieldRows::TextRole).toString();
    }
    static bool removable(const FieldRows &rows, int position) {
        return rows.data(rows.index(position), FieldRows::RemovableRole).toBool();
    }
};

QTEST_GUILESS_MAIN(FieldRowsTest)
#include "tst_field-rows.moc"
