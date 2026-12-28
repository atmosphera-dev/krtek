// SPDX-License-Identifier: GPL-3.0-or-later
#include "grouped-text.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

constexpr GroupedFormat account{};
constexpr GroupedFormat voucher{.allowsLetters = true,
                                .separator = u'-',
                                .groupLength = 4,
                                .maxLength = 16,
                                .endsWithSeparator = true};

// A text with its caret, as "12|34".
struct Field {
    explicit Field(const QString &marked)
        : text(QString(marked).remove(u'|')), caret(static_cast<int>(marked.indexOf(u'|'))) {}
    QString text;
    int caret;
};

QString marked(const GroupedText &field) {
    return QString(field.text).insert(field.caret, u'|');
}

} // namespace

class GroupedTextTest : public QObject {
    Q_OBJECT

private slots:
    void groupsAValue() {
        QCOMPARE(grouped(u""_s, account), u""_s);
        QCOMPARE(grouped(u"1234"_s, account), u"1234"_s);
        QCOMPARE(grouped(u"123456789"_s, account), u"1234 5678 9"_s);
        QCOMPARE(grouped(u"ABCD"_s, voucher), u"ABCD-"_s);
        QCOMPARE(grouped(u"ABCDEFGHIJKLMNOP"_s, voucher), u"ABCD-EFGH-IJKL-MNOP"_s);
    }

    void takesOnlyWhatIsAllowed() {
        QCOMPARE(ungrouped(u"12a4-5 \u0664"_s, account), u"1245"_s);
        QCOMPARE(ungrouped(u"ab-c1\u00e4"_s, voucher), u"ABC1"_s);
    }

    void groupsWhileTyping_data() {
        QTest::addColumn<bool>("isVoucher");
        QTest::addColumn<QString>("typed");
        QTest::addColumn<QString>("shown");
        QTest::newRow("in a group") << false << u"123|"_s << u"123|"_s;
        QTest::newRow("a new group") << false << u"12345|"_s << u"1234 5|"_s;
        QTest::newRow("in the middle") << false << u"129|34 5678"_s << u"129|3 4567 8"_s;
        // The next digit goes behind the space, so that is where the caret is.
        QTest::newRow("up to a space") << false << u"1234|5 678"_s << u"1234 |5678"_s;
        QTest::newRow("a letter") << false << u"12a|3"_s << u"12|3"_s;
        QTest::newRow("pasted") << false << u"1234 5678 9012 3456|"_s << u"1234 5678 9012 3456|"_s;
        QTest::newRow("a selection replaced") << false << u"17|8"_s << u"17|8"_s;
        QTest::newRow("a full group") << true << u"abcd|"_s << u"ABCD-|"_s;
        QTest::newRow("too much") << true << u"ABCD-EFGH-IJKL-MNOPQR|"_s
                                  << u"ABCD-EFGH-IJKL-MNOP|"_s;
        QTest::newRow("too much in the middle")
            << true << u"ABxyzCD-EFGH-IJKL-MN|"_s << u"ABXY-ZCDE-FGHI-JKLM|"_s;
        // What was there stays, and what is new is cut.
        QTest::newRow("no room") << true << u"X|ABCD-EFGH-IJKL-MNOP"_s << u"|ABCD-EFGH-IJKL-MNOP"_s;
    }
    void groupsWhileTyping() {
        QFETCH(bool, isVoucher);
        QFETCH(QString, typed);
        const Field field(typed);
        const auto result = afterTyping(field.text, field.caret, isVoucher ? voucher : account);
        QTEST(marked(result), "shown");
        QCOMPARE(result.value, ungrouped(result.text, isVoucher ? voucher : account));
    }

    void backspaceSkipsTheSeparator_data() {
        QTest::addColumn<QString>("before");
        QTest::addColumn<QString>("after");
        QTest::newRow("at the end") << u"1234 5|"_s << u"1234|"_s;
        QTest::newRow("behind a space") << u"1234 |5678"_s << u"123|5 678"_s;
        QTest::newRow("in a group") << u"12|34 5678"_s << u"1|345 678"_s;
        QTest::newRow("at the start") << u"|1234 5"_s << u"|1234 5"_s;
        QTest::newRow("the last one") << u"1|"_s << u"|"_s;
    }
    void backspaceSkipsTheSeparator() {
        QFETCH(QString, before);
        const Field field(before);
        QTEST(marked(afterBackspace(field.text, field.caret, account)), "after");
    }

    void backspaceTakesATrailingSeparatorAlong() {
        const Field field(u"ABCD-|"_s);
        QCOMPARE(marked(afterBackspace(field.text, field.caret, voucher)), u"ABC|"_s);
    }

    void deleteSkipsTheSeparator_data() {
        QTest::addColumn<QString>("before");
        QTest::addColumn<QString>("after");
        QTest::newRow("in front of a space") << u"1234| 5678"_s << u"1234 |678"_s;
        QTest::newRow("in a group") << u"1|234 5"_s << u"1|345"_s;
        QTest::newRow("at the end") << u"1234 5|"_s << u"1234 5|"_s;
    }
    void deleteSkipsTheSeparator() {
        QFETCH(QString, before);
        const Field field(before);
        QTEST(marked(afterDelete(field.text, field.caret, account)), "after");
    }
};

QTEST_GUILESS_MAIN(GroupedTextTest)
#include "tst_grouped-text.moc"
