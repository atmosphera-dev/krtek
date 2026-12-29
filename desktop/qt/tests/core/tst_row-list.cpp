// SPDX-License-Identifier: GPL-3.0-or-later
#include "row-list.h"

#include <QAbstractItemModelTester>
#include <QPersistentModelIndex>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::RowsOf;

struct TestRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(int value MEMBER value)

public:
    QString key{};
    int value = 0;

    bool operator==(const TestRow &) const = default;
};

namespace {

QList<TestRow> rowsOf(const QString &keys) {
    QList<TestRow> rows;
    for (const QChar key : keys)
        rows << TestRow{.key = key, .value = key.unicode()};
    return rows;
}

} // namespace

class RowListTest : public QObject {
    Q_OBJECT

private slots:
    void hasARoleForEachProperty() {
        RowsOf<TestRow> list;
        list.setRows({{u"a"_s, 7}});
        const auto names = list.roleNames();
        QCOMPARE(names.size(), 2);
        QCOMPARE(list.data(list.index(0), names.key("key")), u"a"_s);
        QCOMPARE(list.data(list.index(0), names.key("value")), 7);
        QCOMPARE(list.data(list.index(0), Qt::DisplayRole), QVariant());
        QCOMPARE(list.data({}, names.key("key")), QVariant());
    }

    void keepsTheRowsThatAreStillThere_data() {
        QTest::addColumn<QString>("before");
        QTest::addColumn<QString>("after");
        QTest::addColumn<int>("countChanges");
        QTest::newRow("first") << u""_s << u"abc"_s << 1;
        QTest::newRow("same") << u"abc"_s << u"abc"_s << 0;
        QTest::newRow("removed") << u"abcd"_s << u"bd"_s << 1;
        QTest::newRow("added") << u"bd"_s << u"abcde"_s << 1;
        QTest::newRow("moved") << u"abcd"_s << u"dbca"_s << 0;
        QTest::newRow("all at once") << u"abcd"_s << u"xdyb"_s << 0;
        QTest::newRow("none left") << u"ab"_s << u""_s << 1;
    }

    void keepsTheRowsThatAreStillThere() {
        QFETCH(QString, before);
        QFETCH(QString, after);
        QFETCH(int, countChanges);
        RowsOf<TestRow> list;
        const QAbstractItemModelTester tester(
            &list, QAbstractItemModelTester::FailureReportingMode::Fatal);
        list.setRows(rowsOf(before));
        QHash<QChar, QPersistentModelIndex> kept;
        for (int i = 0; i < before.size(); ++i)
            kept[before[i]] = list.index(i);
        QSignalSpy counted(&list, &krtek::RowList::countChanged);
        QSignalSpy changed(&list, &QAbstractItemModel::dataChanged);
        list.setRows(rowsOf(after));
        QCOMPARE(list.rows(), rowsOf(after));
        QCOMPARE(counted.size(), countChanges);
        QCOMPARE(changed.size(), 0);
        for (const auto &[key, index] : kept.asKeyValueRange())
            QCOMPARE(index.isValid() ? index.row() : -1, int(after.indexOf(key)));
    }

    void tellsWhichRowHasChanged() {
        RowsOf<TestRow> list;
        list.setRows(rowsOf(u"abc"_s));
        QSignalSpy changed(&list, &QAbstractItemModel::dataChanged);
        auto rows = rowsOf(u"abc"_s);
        rows[1].value = 0;
        list.setRows(rows);
        QCOMPARE(changed.size(), 1);
        QCOMPARE(changed.first().first().toModelIndex().row(), 1);
    }
};

QTEST_APPLESS_MAIN(RowListTest)
#include "tst_row-list.moc"
