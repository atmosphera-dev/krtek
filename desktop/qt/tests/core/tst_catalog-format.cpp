// SPDX-License-Identifier: GPL-3.0-or-later
#include "catalog-format.h"

#include <QTest>

using namespace Qt::StringLiterals;
using krtek::formatStyledText;
using krtek::formatText;
using krtek::TextArguments;

class CatalogFormatTest : public QObject {
    Q_OBJECT

private slots:
    void fillsInArguments() {
        QCOMPARE(formatText(u"%(sent)d sent, %(loss)d%% loss, %(name)s"_s,
                            {{u"sent"_s, 5}, {u"loss"_s, 12.9}, {u"name"_s, u"a.b"_s}}),
                 u"5 sent, 12% loss, a.b"_s);
        QCOMPARE(formatText(u"%s of %d"_s, TextArguments(QVariantList{u"3"_s, u"4"_s})),
                 u"3 of 4"_s);
    }

    void neverReadsAnArgumentAsText() {
        QCOMPARE(formatText(u"%(a)s %(b)s"_s, {{u"a"_s, u"%(b)s %%"_s}, {u"b"_s, u"x"_s}}),
                 u"%(b)s %% x"_s);
    }

    void leavesTextsWithoutArgumentsAlone() {
        QCOMPARE(formatText(u"100%% of %(name)s"_s, {}), u"100%% of %(name)s"_s);
    }

    void showsAPlaceWithoutArgument() {
        QCOMPARE(formatText(u"%(a)s %(b)s %s"_s, {{u"a"_s, 1}}), u"1 %(b)s %s"_s);
    }

    // The cases of html-formatter.spec.ts.
    void marksTexts_data() {
        QTest::addColumn<QString>("text");
        QTest::addColumn<QString>("styled");
        const auto em = [](const QString &text) {
            return u"<font color=\"#f5efe6\"><b>"_s + text + u"</b></font>"_s;
        };
        QTest::newRow("middle bold") << u"Some <b>bold</b> text"_s << u"Some <b>bold</b> text"_s;
        QTest::newRow("starting bold") << u"<b>Some</b> bold text"_s << u"<b>Some</b> bold text"_s;
        QTest::newRow("ending bold") << u"Some bold <b>text</b>"_s << u"Some bold <b>text</b>"_s;
        QTest::newRow("multiple bold") << u"Some <b>bold</b> and <b>more bold</b> text"_s
                                       << u"Some <b>bold</b> and <b>more bold</b> text"_s;
        QTest::newRow("no tag") << u"Some non bold text"_s << u"Some non bold text"_s;
        QTest::newRow("middle emphasis")
            << u"Some <em>emphasized</em> text"_s << u"Some "_s + em(u"emphasized"_s) + u" text"_s;
        QTest::newRow("starting emphasis")
            << u"<em>Some</em> emphasized text"_s << em(u"Some"_s) + u" emphasized text"_s;
        QTest::newRow("ending emphasis")
            << u"Some emphasized <em>text</em>"_s << u"Some emphasized "_s + em(u"text"_s);
        QTest::newRow("both") << u"Some <b>bold</b> and <em>emphasized</em> text"_s
                              << u"Some <b>bold</b> and "_s + em(u"emphasized"_s) + u" text"_s;
        QTest::newRow("link") << u"See <a>Manage devices</a>."_s
                              << u"See <a href=\"a\"><b>Manage devices</b></a>."_s;
        QTest::newRow("new line") << u"One\n<b>two</b>"_s << u"One<br><b>two</b>"_s;
    }

    void marksTexts() {
        QFETCH(QString, text);
        QFETCH(QString, styled);
        QCOMPARE(formatStyledText(text, {}), styled);
    }

    void givesBoldPartsAColor() {
        QCOMPARE(krtek::emphasizeBold(formatStyledText(u"<b>Take care</b>, a &lt; <b>%s</b>"_s,
                                                       TextArguments(QVariantList{u"<b>"_s}))),
                 u"<font color=\"#f5efe6\"><b>Take care</b></font>, a &amp;lt; "
                 "<font color=\"#f5efe6\"><b>&lt;b&gt;</b></font>"_s);
    }

    void showsEverythingElse() {
        QCOMPARE(formatStyledText(u"a < b & <i>c</i> <b>d"_s, {}),
                 u"a &lt; b &amp; &lt;i&gt;c&lt;/i&gt; &lt;b&gt;d"_s);
    }

    void neverReadsAnArgumentAsMarkup() {
        QCOMPARE(formatStyledText(u"Remove <em>%(name)s</em> %(name)s?"_s,
                                  {{u"name"_s, u"<b>x</b></em><img src=\"y\">"_s}})
                     .count(u'<'),
                 4);
        QCOMPARE(formatStyledText(u"%s <b>%s</b> %s"_s,
                                  TextArguments(QVariantList{u"<b>"_s, u"</b>"_s, u"&lt;"_s})),
                 u"&lt;b&gt; <b>&lt;/b&gt;</b> &amp;lt;"_s);
    }
};

QTEST_APPLESS_MAIN(CatalogFormatTest)
#include "tst_catalog-format.moc"
