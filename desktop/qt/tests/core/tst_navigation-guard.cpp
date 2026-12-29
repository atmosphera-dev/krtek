// SPDX-License-Identifier: GPL-3.0-or-later
#include "navigation-guard.h"

#include <QSignalSpy>
#include <QTest>

#include <optional>

using krtek::LeaveGuard;
using krtek::LeaveQuestion;

// The cases about leaving of shared-pieces.spec.ts and leave-saved.spec.ts.
class NavigationGuardTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_guard = {};
        m_left = 0;
    }

    void leavesRightAwayWhenNothingIsProtected() {
        const LeaveQuestion clean(m_guard);
        leave();
        QCOMPARE(m_left, 1);
        QVERIFY(!clean.asking());
    }

    void asksFirstAndLeavesWhenTheUserAgrees() {
        LeaveQuestion question(m_guard);
        QSignalSpy changes(&question, &LeaveQuestion::askingChanged);
        question.setState(true, false);
        leave();
        QCOMPARE(m_left, 0);
        QVERIFY(question.asking());

        question.discard();
        QCOMPARE(m_left, 1);
        QVERIFY(!question.asking());
        QCOMPARE(changes.count(), 2);
        // The answer counts once.
        question.discard();
        QCOMPARE(m_left, 1);
    }

    void staysWhenTheUserKeepsEditing() {
        LeaveQuestion question(m_guard);
        question.setState(true, false);
        leave();
        question.keepEditing();
        QVERIFY(!question.asking());
        QCOMPARE(m_left, 0);
        leave();
        QVERIFY(question.asking());
    }

    void stopsAskingWhenNothingIsLeftToLose() {
        LeaveQuestion question(m_guard);
        question.setState(true, false);
        question.setState(false, false);
        leave();
        QCOMPARE(m_left, 1);
    }

    void doesNotTakeAwayTheProtectionOfANewerEditor() {
        LeaveQuestion first(m_guard);
        first.setState(true, false);
        LeaveQuestion second(m_guard);
        second.setState(true, false);
        first.setState(false, false);
        leave();
        QVERIFY(second.asking());
        QCOMPARE(m_left, 0);
    }

    void nobodyLeavesWhileSaving() {
        LeaveQuestion question(m_guard);
        question.setState(true, true);
        leave();
        QCOMPARE(m_left, 0);
        QVERIFY(!question.asking());

        // The changes were refused, so there is something to ask about again.
        question.setState(true, false);
        QVERIFY(!question.asking());
        leave();
        QVERIFY(question.asking());
    }

    void stopsAskingWhenSavingStarts() {
        LeaveQuestion question(m_guard);
        question.setState(true, false);
        leave();
        QVERIFY(question.asking());
        question.setState(true, true);
        QVERIFY(!question.asking());
        question.discard();
        QCOMPARE(m_left, 0);
    }

    void leavesWithoutAskingAfterSaving() {
        LeaveQuestion question(m_guard);
        question.setState(true, true);
        question.leaveSaved([this] { ++m_left; });
        QCOMPARE(m_left, 1);
        leave();
        QCOMPARE(m_left, 2);
    }

    void aClosedPageDoesNotTouchAnotherOne() {
        std::optional<LeaveQuestion> closed(std::in_place, m_guard);
        closed->setState(true, true);
        closed.reset();
        leave();
        QCOMPARE(m_left, 1);

        LeaveQuestion other(m_guard);
        other.setState(true, false);
        leave();
        QVERIFY(other.asking());
        QCOMPARE(m_left, 1);
    }

    void canBeClosedByItsOwnAnswer() {
        auto *question = new LeaveQuestion(m_guard);
        question->setState(true, false);
        m_guard.leave([&] {
            delete question;
            ++m_left;
        });
        question->discard();
        QCOMPARE(m_left, 1);
    }

private:
    void leave() {
        m_guard.leave([this] { ++m_left; });
    }

    LeaveGuard m_guard;
    int m_left = 0;
};

QTEST_GUILESS_MAIN(NavigationGuardTest)
#include "tst_navigation-guard.moc"
