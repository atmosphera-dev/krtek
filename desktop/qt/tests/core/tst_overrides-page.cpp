// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/overrides-page.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

class OverridesPageTest : public QObject {
    Q_OBJECT

private slots:
    void saysWhatIsThere_data() {
        QTest::addColumn<bool>("hasOverrides");
        QTest::addColumn<std::optional<ImportResult>>("result");
        QTest::addColumn<QString>("title");
        QTest::addColumn<QString>("help");
        const auto none = u"NO OVERRIDES IMPORTED"_s;
        const auto successful = u"IMPORT SUCCESSFUL"_s;
        using Result = std::optional<ImportResult>;
        QTest::newRow("nothing") << false << Result() << none << QString();
        QTest::newRow("active") << true << Result() << u"OVERRIDES ACTIVE"_s << QString();
        QTest::newRow("text") << true << Result({.worked = true}) << successful
                              << u"Import of text was successful, overrides are now active."_s;
        // Those from before are still active, but this is about the import.
        QTest::newRow("bad text") << true << Result({.worked = false}) << none
                                  << u"Import of text was unsuccessful, please try again."_s;
        QTest::newRow("file")
            << false << Result({.worked = true, .fileName = u"a.json"_s}) << successful
            << u"Import of file a.json was successful, overrides are now active."_s;
        QTest::newRow("bad file") << false << Result({.worked = false, .fileName = u"a.json"_s})
                                  << none
                                  << u"Import of file a.json was unsuccessful, please try again."_s;
    }
    void saysWhatIsThere() {
        QFETCH(bool, hasOverrides);
        QFETCH(std::optional<ImportResult>, result);
        const auto page = overridesPage(hasOverrides, result, Catalog());
        QTEST(page.title, "title");
        QTEST(page.help, "help");
        QCOMPARE(page.hasResult, result.has_value());
        QCOMPARE(page.worked, result && result->worked);
        QCOMPARE(page.canClear, hasOverrides);
        QCOMPARE(page.failed(), result && !result->worked);
        if (page.failed())
            QCOMPARE(page.iconName(), u"error"_s);
        else if (page.title == u"NO OVERRIDES IMPORTED"_s)
            QCOMPARE(page.iconName(), u"storage"_s);
        else
            QCOMPARE(page.iconName(), u"check"_s);
    }
};

QTEST_APPLESS_MAIN(OverridesPageTest)
#include "tst_overrides-page.moc"
