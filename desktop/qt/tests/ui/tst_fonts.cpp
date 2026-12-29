// SPDX-License-Identifier: GPL-3.0-or-later
#include "fonts.h"

#include <QFont>
#include <QGlyphRun>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QRawFont>
#include <QTest>
#include <QTextCharFormat>
#include <QTextLayout>

using namespace Qt::StringLiterals;

namespace {

// The fonts that a text is drawn with, as "family weight". Qt adds the foundry to the family when two
// of them have made the weights of a font.
QStringList usedFonts(const QString &text, const QFont &font) {
    QTextLayout layout(text, font);
    layout.beginLayout();
    layout.createLine();
    layout.endLayout();
    QStringList used;
    for (const auto &run : layout.glyphRuns()) {
        const QRawFont raw = run.rawFont();
        used << u"%1 %2"_s.arg(raw.familyName().section(u" ["_s, 0, 0)).arg(raw.weight());
    }
    return used;
}

// The font of a TextStyle.
QFont styleFont(bool display, int weight, int size) {
    QQmlEngine engine;
    QQmlComponent component(&engine);
    component.setData("import Krtek.Ui\nTextStyle { lineHeight: 30 }", {});
    const std::unique_ptr<QObject> style(component.createWithInitialProperties(
        {{u"display"_s, display}, {u"weight"_s, weight}, {u"size"_s, size}}));
    if (!style)
        qFatal("%ls", qUtf16Printable(component.errorString()));
    return style->property("font").value<QFont>();
}

QFont displayFont(int size) {
    return styleFont(true, 600, size);
}

// How wide a text is when a part of another one makes it as heavy as this.
double partWidth(const QString &text, const QFont &font, int weight) {
    QTextCharFormat heavier;
    heavier.setFontWeight(weight);
    QTextLayout layout(text, font);
    layout.setFormats({{0, int(text.size()), heavier}});
    layout.beginLayout();
    const QTextLine line = layout.createLine();
    layout.endLayout();
    return line.naturalTextWidth();
}

// Whether a letter is drawn with the form that the font has for it first.
bool hasFirstForm(QChar letter, const QFont &font) {
    QTextLayout layout(letter, font);
    layout.beginLayout();
    layout.createLine();
    layout.endLayout();
    const auto run = layout.glyphRuns().value(0);
    return run.glyphIndexes() == run.rawFont().glyphIndexesForString(letter);
}

} // namespace

class FontsTest : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { krtek::ui::installFonts(); }

    void fillsGapsWithTheFontsOfThePackage_data() {
        QTest::addColumn<QString>("family");
        QTest::addColumn<int>("weight");
        QTest::addColumn<QString>("text");
        QTest::addColumn<QStringList>("used");
        const auto body = u"Atkinson Hyperlegible Next"_s;
        QTest::newRow("body") << body << 400 << u"Krtek"_s << QStringList{body + " 400"_L1};
        QTest::newRow("title") << body << 600 << u"Krtek"_s << QStringList{body + " 600"_L1};
        QTest::newRow("display") << u"Fraunces"_s << 600 << u"Krtek"_s
                                 << QStringList{u"Fraunces 600"_s};
        QTest::newRow("Cyrillic") << body << 400 << u"\u043f\u043e\u0434"_s
                                  << QStringList{u"Open Sans 400"_s};
        QTest::newRow("Cyrillic title")
            << body << 600 << u"\u043f\u043e\u0434"_s << QStringList{u"Open Sans 600"_s};
        QTest::newRow("Cyrillic display")
            << u"Fraunces"_s << 600 << u"\u043f\u043e\u0434"_s << QStringList{u"Open Sans 600"_s};
        QTest::newRow("Thai") << body << 400 << u"\u0e40\u0e0a"_s
                              << QStringList{u"Noto Sans Thai 400"_s};
        QTest::newRow("Burmese") << body << 400 << u"\u1001\u103b"_s
                                 << QStringList{u"Noto Sans Myanmar 400"_s};
    }
    void fillsGapsWithTheFontsOfThePackage() {
        QFETCH(QString, family);
        QFETCH(int, weight);
        QFETCH(QString, text);
        QTEST(usedFonts(text, styleFont(family == u"Fraunces", weight, 16)), "used");
    }

    // With the letters of that weight, and not with those of the text around it drawn thicker.
    void aPartOfATextCanBeBold() {
        const QString text = u"Calm Heron"_s;
        const QFont regular = styleFont(false, 400, 15);
        const double regularWidth = partWidth(text, regular, 400);
        QVERIFY(partWidth(text, regular, 700) > regularWidth + 1);
        for (const int weight : {600, 700})
            QCOMPARE(partWidth(text, regular, weight),
                     partWidth(text, styleFont(false, weight, 15), weight));
    }

    // The display font has other forms of these letters for small text.
    void takesTheFormsForTheSize() {
        for (const QChar letter : u"&nh"_s) {
            QVERIFY(hasFirstForm(letter, displayFont(23)));
            QVERIFY(!hasFirstForm(letter, displayFont(17)));
        }
    }
};

QTEST_MAIN(FontsTest)
#include "tst_fonts.moc"
