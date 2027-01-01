// SPDX-License-Identifier: GPL-3.0-or-later
// Every page in the smallest window, in every language. ctest runs each language by itself. They are
// listed in tests/CMakeLists.txt, and nowhere else.
#include "every-route.h"

#include <QDir>
#include <QFile>
#include <QRegularExpression>
#include <QtMath>

#include <algorithm>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

// All of them, or the one that ctest wants now.
QStringList languagesToTry() {
    const QString part = qEnvironmentVariable("KRTEK_TEST_PART");
    return part.isEmpty() ? QStringLiteral(TEST_PARTS).split(u' ') : QStringList{part};
}

// The translations in a file, as they are written there.
QStringList translationsIn(const QString &language, const QString &domain) {
    QFile file(u":/krtek/locales/%1/%2.po"_s.arg(language, domain));
    if (!file.open(QIODevice::ReadOnly))
        qFatal("No texts");
    static const QRegularExpression translation(u"^msgstr(?:\\[\\d\\])? \"(.+)\"$"_s,
                                                QRegularExpression::MultilineOption);
    QStringList texts;
    for (const auto &match : translation.globalMatch(QString::fromUtf8(file.readAll())))
        texts << match.captured(1).replace(u"\\\""_s, u"\""_s);
    return texts;
}

// Whether a text comes from the app's own catalog, with anything for the arguments. Those of Mullvad's
// app are as long there.
class OwnTexts {
public:
    explicit OwnTexts(const QString &language) : m_others(translationsIn(language, u"messages"_s)) {
        static const QRegularExpression argument(u"%\\(\\w+\\)[sd]"_s);
        for (const auto &text : translationsIn(language, u"krtek"_s)) {
            auto parts = text.split(argument);
            for (auto &part : parts)
                part = QRegularExpression::escape(part);
            m_patterns << QRegularExpression(
                QRegularExpression::anchoredPattern(parts.join(u".*"_s)));
        }
    }

    qsizetype size() const { return m_patterns.size(); }
    bool contains(const QString &text) const {
        return !m_others.contains(text) &&
               std::ranges::any_of(m_patterns,
                                   [&text](const auto &own) { return own.match(text).hasMatch(); });
    }

private:
    QStringList m_others;
    QList<QRegularExpression> m_patterns;
};

// Most texts wrap. What doesn't is one long word, and what has only one line and ends with "...". That is
// for long names, and there are none in the scenes of this test.
QStringList cutTexts(AppForTests &app, const OwnTexts &texts) {
    QStringList cut;
    for (const auto &type : {u"UiText"_s, u"LineText"_s, u"MarkedText"_s}) {
        for (const auto *item : app.items(type)) {
            const QString text = item->property("text").toString();
            const bool isTooLong = item->property("contentWidth").toReal() > item->width() + 1;
            if (!item->size().isEmpty() && (isTooLong || item->property("truncated").toBool()) &&
                texts.contains(text))
                cut << u"%1 (needs %2, has %3)"_s.arg(text)
                           .arg(qCeil(item->implicitWidth()))
                           .arg(qFloor(item->width()));
        }
    }
    return cut;
}

} // namespace

class TranslatedPagesTest : public QObject {
    Q_OBJECT

private slots:
    void hasAllLanguages() {
        auto listed = QStringLiteral(TEST_PARTS).split(u' ');
        listed.sort();
        QCOMPARE(listed, QDir(u":/krtek/locales"_s).entryList(QDir::Dirs, QDir::Name));
    }

    void cutsNoText_data() {
        QTest::addColumn<QString>("language");
        QTest::addColumn<QString>("scene");
        QTest::addColumn<QList<Route>>("pages");
        const QList<Route> main{Route::Main};
        const QList<std::pair<QString, QList<Route>>> scenes{
            {u"both-connected"_s, allPages()},
            {u"split-dns-needs-attention"_s, allPages()},
            {u"tunnel-with-conditions"_s, {Route::WireGuardSettings, Route::WireGuardAutoSwitch}},
            // What the status says.
            {u"tunnel-paused"_s, main},
            {u"tunnel-without-network"_s, main},
            {u"tunnel-waits-for-mullvad"_s, main},
            {u"tunnel-failed"_s, main},
            {u"blocked-with-tunnel"_s, main},
            {u"locked-down"_s, main},
            {u"unprotected"_s, main},
        };
        for (const QString &language : languagesToTry()) {
            for (const auto &[scene, pages] : scenes)
                QTest::addRow("%s %s", qPrintable(language), qPrintable(scene))
                    << language << scene << pages;
        }
    }

    void cutsNoText() {
        QFETCH(const QString, language);
        QFETCH(const QString, scene);
        QFETCH(const QList<Route>, pages);
        const QDateTime now(QDate(2026, 12, 28), QTime(12, 0), QTimeZone::UTC);
        AppForTests app({.scene = scene, .now = now, .language = language, .apps = oneApp()});
        app.resize({640, 480});
        const OwnTexts texts(language);
        QVERIFY(texts.size() > 400);
        QStringList cut;
        int opened = 0;
        for (const auto route : pages) {
            if (!openPage(app, route))
                continue;
            settledTexts(app);
            app.window.grabWindow();
            for (const auto &text : cutTexts(app, texts))
                cut << nameOf(route) + u": "_s + text;
            ++opened;
        }
        QVERIFY(opened > pages.size() / 2);
        cut.removeDuplicates();
        QVERIFY2(cut.isEmpty(), qPrintable(cut.join(u'\n')));
    }

    // It hangs below the button and takes room from the commands.
    void saysCopiedInAShortWord_data() {
        QTest::addColumn<QString>("language");
        for (const QString &language : languagesToTry())
            QTest::newRow(qPrintable(language)) << language;
    }

    void saysCopiedInAShortWord() {
        QFETCH(const QString, language);
        AppForTests app({.startService = false,
                         .serviceCommand = {u"echo"_s, u"ActiveState=inactive"_s},
                         .language = language});
        app.resize({640, 480});
        const QString word = app.catalog.text(translatable("", "Copied"));
        QQuickItem *note = nullptr;
        QTRY_VERIFY([&] {
            const auto texts = app.items(u"UiText"_s);
            const auto found = std::ranges::find_if(
                texts, [&](const auto *item) { return item->property("text") == word; });
            note = found == texts.end() ? nullptr : *found;
            return note;
        }());
        QVERIFY2(note->implicitWidth() <= 90,
                 qPrintable(u"%1 has %2"_s.arg(word).arg(note->implicitWidth())));
        QCOMPARE(note->property("lineCount").toInt(), 1);
    }
};

QTEST_MAIN(TranslatedPagesTest)
#include "tst_translated-pages.moc"
