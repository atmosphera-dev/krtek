// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/problem-report-page.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::desktop;

class ProblemReportPageTest : public QObject {
    Q_OBJECT

    Catalog m_catalog;

    ProblemReportPage page(const ProblemReportState &state) const {
        return problemReportPage(state, m_catalog);
    }

private slots:
    void needsAMessage() {
        QVERIFY(!page({}).canReview);
        QVERIFY(!page({.message = u" \n\t"_s}).canReview);
        QVERIFY(page({.message = u" x"_s}).canReview);
        QVERIFY(page({}).canViewLogs);
    }

    void waitsForTheLogs() {
        const auto waiting = page({.message = u"x"_s, .isCollecting = true});
        QVERIFY(!waiting.canReview);
        QVERIFY(!waiting.canViewLogs);
    }

    void showsWhatGoesOut() {
        const ProblemReportState state{
            .message = u"Help"_s, .isReviewing = true, .appVersion = u"2026.5"_s};
        const auto shown = page(state);
        QVERIFY(shown.isReviewing);
        QCOMPARE(shown.issueText, u"Help\n\nApp version: 2026.5\nPlatform: linux"_s);
        QCOMPARE(issueFor(state, m_catalog).body, shown.issueText);
        QCOMPARE(issueFor(state, m_catalog).title, u"Report a problem"_s);
        QVERIFY(!shown.hasToBePasted);
        QVERIFY(page({.message = QString(5000, u'x')}).hasToBePasted);
    }

    void needsTheInternetForTheNewVersion() {
        QVERIFY(page({}).canUpdate);
        QVERIFY(!page({.isInternetBlocked = true}).canUpdate);
    }
};

QTEST_GUILESS_MAIN(ProblemReportPageTest)
#include "tst_problem-report-page.moc"
