// SPDX-License-Identifier: GPL-3.0-or-later
#include "version-info.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::versions;

class VersionInfoTest : public QObject {
    Q_OBJECT

private slots:
    void knowsABetaVersion() {
        QVERIFY(isBeta(u"2027.1-beta2"_s));
        for (const auto &version : {u"2027.1"_s, u"2027.1-beta"_s, u"2027.1-beta2-dev"_s, u""_s})
            QVERIFY(!isBeta(version));
    }

    void comparesOnlyRealVersions() {
        QVERIFY(fitTogether(u"2026.5"_s, u"2026.5"_s));
        QVERIFY(!fitTogether(u"2026.5"_s, u"2026.6"_s));
        QVERIFY(fitTogether(u"2026.5"_s, {}));
        QVERIFY(fitTogether(u"2026.5-dev-1a2b3c"_s, u"2026.6"_s));
        QVERIFY(!isDevelopment(u"2026.5-beta1"_s));
    }

    void leavesOutAZeroAtTheEnd() {
        QCOMPARE(shownVersion(u"2026.5.0"_s), u"2026.5"_s);
        QCOMPARE(shownVersion(u"2026.5-beta1"_s), u"2026.5-beta1"_s);
    }

    // From test/unit/changelog.spec.ts, "should show Linux items".
    void showsTheEntriesForLinux() {
        const auto changelog = parseChangelog(u"Changelog item 1\n"
                                              "[Windows] Changelog item 2\n"
                                              "[macOS] Changelog item 3\n"
                                              "[linux] Changelog item 4\n"
                                              "[Windows, macOS] Changelog item 5\n"
                                              "[Windows,linux] Changelog item 6\n"
                                              "[Windows, macOS,linux] Changelog item 7"_s);
        QCOMPARE(changelog, (QStringList{u"Changelog item 1"_s, u"Changelog item 4"_s,
                                         u"Changelog item 6"_s, u"Changelog item 7"_s}));
    }

    void skipsEmptyLinesAndKeepsOtherBrackets() {
        QCOMPARE(parseChangelog(u"\n  One [or two] \r\n\n[Linux]Three\n[open"_s),
                 (QStringList{u"One [or two]"_s, u"Three"_s, u"[open"_s}));
        QCOMPARE(parseChangelog({}), QStringList());
    }
};

QTEST_APPLESS_MAIN(VersionInfoTest)
#include "tst_version-info.moc"
