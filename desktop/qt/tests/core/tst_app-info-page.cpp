// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings/app-info-page.h"

#include "catalog-language.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

class AppInfoPageTest : public QObject {
    Q_OBJECT

private slots:
    void showsTheVersion() {
        const Catalog catalog;
        auto page = appInfoPage({.version = u"2026.5"_s}, catalog);
        QCOMPARE(page.version, u"2026.5"_s);
        QCOMPARE(page.versionProblem, QString());
        QCOMPARE(page.update, QString());
        page = appInfoPage({.isConsistent = false, .suggested = versions::Upgrade{u"2027.1"_s}},
                           catalog);
        QCOMPARE(page.versionProblem, u"App is out of sync. Please quit and restart."_s);
        QCOMPARE(page.update, u"2027.1"_s);
    }

    void aBetaVersionIsInTheProgramAlready() {
        const Catalog catalog;
        const auto stable =
            appInfoPage({.version = u"2026.5"_s, .showBetaReleases = true}, catalog);
        QVERIFY(stable.canJoinBeta && stable.joinsBeta);
        QCOMPARE(stable.betaHelp,
                 u"Enable to get notified when new beta versions of the app are released."_s);
        const auto beta = appInfoPage({.version = u"2026.5-beta1"_s}, catalog);
        QVERIFY(!beta.canJoinBeta && !beta.joinsBeta);
        QCOMPARE(beta.betaHelp, u"This option is unavailable while using a beta version."_s);
    }

    void namesEveryLanguage() {
        Catalog catalog;
        const auto names = languageNames(catalog);
        QCOMPARE(names.size(), 22);
        QCOMPARE(names.first(), u"System default"_s);
        QCOMPARE(names.mid(1, 3), (QStringList{u"Dansk"_s, u"Deutsch"_s, u"English"_s}));
        QCOMPARE(names.last(), u"繁體中文"_s);
        // Only the first one is in the language of the app.
        catalog.setLanguage(u"de"_s);
        QCOMPARE(languageNames(catalog).mid(1), names.mid(1));
    }

    void aPositionIsASetting() {
        QCOMPARE(languagePosition(u"system"_s), 0);
        QCOMPARE(languageAt(0), u"system"_s);
        for (int i = 1; i <= languages().size(); ++i)
            QCOMPARE(languagePosition(languageAt(i)), i);
        QCOMPARE(languageAt(2), u"de"_s);
        // From a newer version, or the test language of the old app.
        QCOMPARE(languagePosition(u"xx"_s), -1);
    }
};

QTEST_APPLESS_MAIN(AppInfoPageTest)
#include "tst_app-info-page.moc"
