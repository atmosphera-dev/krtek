// SPDX-License-Identifier: GPL-3.0-or-later
#include "fonts.h"

#include <QFont>
#include <QGlyphRun>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QRawFont>
#include <QTest>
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
QFont displayFont(int size) {
    QQmlEngine engine;
    QQmlComponent component(&engine);
    component.setData("import Krtek.Ui\nTextStyle { display: true; weight: 600; lineHeight: 30 }",
                      {});
    const std::unique_ptr<QObject> style(
        component.createWithInitialProperties({{u"size"_s, size}}));
    if (!style)
        qFatal("%ls", qUtf16Printable(component.errorString()));
    return style->property("font").value<QFont>();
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
        QFont font(family);
        font.setPixelSize(16);
        font.setWeight(static_cast<QFont::Weight>(weight));
        // As in TextStyle.qml.
        font.setVariableAxis("wght", static_cast<float>(weight));
        QTEST(usedFonts(text, font), "used");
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
