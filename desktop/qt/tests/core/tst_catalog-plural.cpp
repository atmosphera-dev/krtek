// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-plural.h"

#include <QTest>

using namespace Qt::StringLiterals;
using krtek::PluralRule;

class CatalogPluralTest : public QObject {
    Q_OBJECT

private slots:
    void englishHasOneAndMany() {
        const PluralRule rule;
        QCOMPARE(rule.form(1), 0);
        QCOMPARE(rule.form(0), 1);
        QCOMPARE(rule.form(2), 1);
    }

    void readsTheRulesOfTheFiles_data() {
        QTest::addColumn<QString>("header");
        QTest::addColumn<QList<int>>("numbers");
        QTest::addColumn<QList<int>>("forms");
        QTest::newRow("Japanese") << u"nplurals=1; plural=0;"_s << QList{0, 1, 5} << QList{0, 0, 0};
        QTest::newRow("French") << u"nplurals=2; plural=(n > 1);"_s << QList{0, 1, 2}
                                << QList{0, 0, 1};
        QTest::newRow("Polish")
            << u"nplurals=4; plural=(n==1 ? 0 : (n%10>=2 && n%10<=4) && (n%100<12 || n%100>14) ? 1 : n!=1 && (n%10>=0 && n%10<=1) || (n%10>=5 && n%10<=9) || (n%100>=12 && n%100<=14) ? 2 : 3);"_s
            << QList{1, 2, 4, 5, 11, 12, 21, 22, 112, 122} << QList{0, 1, 1, 2, 2, 2, 2, 1, 2, 1};
        QTest::newRow("Russian")
            << u"nplurals=4; plural=((n%10==1 && n%100!=11) ? 0 : ((n%10 >= 2 && n%10 <=4 && (n%100 < 12 || n%100 > 14)) ? 1 : ((n%10 == 0 || (n%10 >= 5 && n%10 <=9)) || (n%100 >= 11 && n%100 <= 14)) ? 2 : 3));"_s
            << QList{1, 2, 5, 11, 12, 21, 22, 25} << QList{0, 1, 2, 2, 2, 0, 1, 2};
        QTest::newRow("Arabic")
            << u"nplurals=6; plural=(n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 && n%100<=99 ? 4 : 5);"_s
            << QList{0, 1, 2, 3, 10, 11, 99, 100, 102, 103} << QList{0, 1, 2, 3, 3, 4, 4, 5, 5, 3};
    }

    void readsTheRulesOfTheFiles() {
        QFETCH(QString, header);
        QFETCH(QList<int>, numbers);
        QFETCH(QList<int>, forms);
        const auto rule = PluralRule::parse(header);
        QVERIFY(rule);
        QList<int> found;
        for (const int number : numbers)
            found << rule->form(number);
        QCOMPARE(found, forms);
    }

    void followsThePrecedenceOfC_data() {
        QTest::addColumn<QString>("expression");
        QTest::addColumn<int>("result");
        QTest::newRow("product before sum") << u"1 + 2 * 3"_s << 7;
        QTest::newRow("from the left") << u"9 - 3 - 2"_s << 4;
        QTest::newRow("parentheses") << u"(9 - 3) / 2"_s << 3;
        QTest::newRow("and before or") << u"1 || 0 && 0"_s << 1;
        QTest::newRow("compared before equal") << u"1 < 2 == 1"_s << 1;
        QTest::newRow("not") << u"!n + !0"_s << 1;
        QTest::newRow("choice of choices") << u"0 ? 1 : 0 ? 2 : 3"_s << 3;
        QTest::newRow("divided by nothing") << u"5 / 0 + 5 % 0"_s << 0;
    }

    void followsThePrecedenceOfC() {
        QFETCH(QString, expression);
        QFETCH(int, result);
        const auto rule = PluralRule::parse(u"nplurals=9; plural="_s + expression + u';');
        QVERIFY(rule);
        QCOMPARE(rule->form(7), result);
    }

    void onlyNamesFormsThatExist() {
        const auto rule = PluralRule::parse(u"nplurals=2; plural=n;");
        QVERIFY(rule);
        QCOMPARE(rule->form(7), 1);
        QCOMPARE(PluralRule::parse(u"nplurals=2; plural=0-n;")->form(7), 0);
        QCOMPARE(PluralRule().form(-1), 0);
    }

    void refusesWhatIsNoRule_data() {
        QTest::addColumn<QString>("header");
        for (const auto *header :
             {"", "nplurals=2;", "nplurals=0; plural=0;", "nplurals=2; plural=;",
              "nplurals=2; plural=(n;", "nplurals=2; plural=n n;", "nplurals=2; plural=n ? 1;",
              "nplurals=2; plural=system(n);", "nplurals=2; plural=n +;",
              "nplurals=2; plural=99999999999999999999;"})
            QTest::newRow(*header ? header : "empty") << QString::fromLatin1(header);
        QTest::newRow("too deep") << u"nplurals=2; plural="_s + QString(5000, u'(') + u'n' +
                                         QString(5000, u')') + u';';
        QTest::newRow("too many signs")
            << u"nplurals=2; plural="_s + QString(500000, u'!') + u"n;"_s;
    }

    void refusesWhatIsNoRule() {
        QFETCH(QString, header);
        QVERIFY(!PluralRule::parse(header));
    }
};

QTEST_APPLESS_MAIN(CatalogPluralTest)
#include "tst_catalog-plural.moc"
