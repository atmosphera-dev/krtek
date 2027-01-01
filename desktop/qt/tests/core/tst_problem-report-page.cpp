// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/problem-report-page.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

class ProblemReportPageTest : public QObject {
    Q_OBJECT

private slots:
    void leadsToTheIssuesWithNothingFilledIn() {
        QCOMPARE(issuesPage, QUrl(u"https://github.com/atmosphera-dev/krtek/issues"_s));
        QVERIFY(!issuesPage.hasQuery());
    }

    void waitsForTheLogs() {
        QVERIFY(problemReportPage({}).canViewLogs);
        QVERIFY(!problemReportPage({.isCollecting = true}).canViewLogs);
    }

    void needsTheInternetForTheNewVersion() {
        QVERIFY(problemReportPage({}).canUpdate);
        QVERIFY(!problemReportPage({.isInternetBlocked = true}).canUpdate);
    }
};

QTEST_GUILESS_MAIN(ProblemReportPageTest)
#include "tst_problem-report-page.moc"
