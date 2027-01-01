// SPDX-License-Identifier: GPL-3.0-or-later
// Every page in several scenes, while the language changes.
// ctest runs each scene by itself. They are listed in tests/CMakeLists.txt, and nowhere else.
#include "every-route.h"

#include <QRegularExpression>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

// As the user does it, on the page with the languages.
void chooseLanguage(AppForTests &app, const QString &language) {
    app.preferences.change([&language](auto &values) { values.preferredLocale = language; });
}

// All of them, or the one that ctest wants now.
QStringList scenesToRun() {
    const QString part = qEnvironmentVariable("KRTEK_TEST_PART");
    return part.isEmpty() ? QStringLiteral(TEST_PARTS).split(u' ') : QStringList{part};
}

} // namespace

class PageLanguagesTest : public QObject {
    Q_OBJECT

private slots:
    // Then a page may compare with the value of another enum.
    void init() { QTest::failOnWarning(QRegularExpression(u"name clash"_s)); }

    void changesEveryTextWithTheLanguage_data() {
        QTest::addColumn<QString>("scene");
        for (const QString &scene : scenesToRun())
            QTest::newRow(qPrintable(scene)) << scene;
    }

    // A page that was open during the change looks like one that opens after it.
    void changesEveryTextWithTheLanguage() {
        QFETCH(const QString, scene);
        const QDateTime now(QDate(2026, 12, 28), QTime(12, 0), QTimeZone::UTC);
        AppForTests app({.scene = scene, .now = now, .apps = oneApp()});
        AppForTests german({.scene = scene, .now = now, .language = u"de"_s, .apps = oneApp()});
        int compared = 0;
        for (const auto route : allPages()) {
            if (!openPage(app, route) || !openPage(german, route))
                continue;
            const auto expected = settledTexts(german);
            const auto before = settledTexts(app);
            chooseLanguage(app, u"de"_s);
            // Nothing is waited for: a later event could hide that a page missed the change.
            QCoreApplication::processEvents();
            if (const auto actual = textsOf(app); actual != expected) {
                for (const auto &text : actual) {
                    if (!expected.contains(text))
                        qWarning().noquote() << nameOf(route) << "still has" << text;
                }
                for (const auto &text : expected) {
                    if (!actual.contains(text))
                        qWarning().noquote() << nameOf(route) << "does not have" << text;
                }
                QTest::qFail("Texts stay as they were", __FILE__, __LINE__);
            }
            QVERIFY2(before != expected, qPrintable(nameOf(route)));
            chooseLanguage(app, PreferenceValues().preferredLocale);
            ++compared;
        }
        QVERIFY(compared > 2);
    }
};

QTEST_MAIN(PageLanguagesTest)
#include "tst_page-languages.moc"
