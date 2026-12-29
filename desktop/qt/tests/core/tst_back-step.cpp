// SPDX-License-Identifier: GPL-3.0-or-later
#include "back-step.h"

#include <QTest>

#include <memory>

using krtek::BackStep;
using krtek::BackSteps;

class BackStepTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_steps = {};
        m_left.clear();
    }

    void aPageWithoutAStepIsLeftItself() { QVERIFY(!m_steps.goBack(1)); }

    void leavesTheNewestStepFirst() {
        auto form = step(1, 1);
        auto review = step(1, 2);
        QVERIFY(m_steps.goBack(1));
        QCOMPARE(m_left, QList<int>{2});
        review.reset();
        QVERIFY(m_steps.goBack(1));
        QCOMPARE(m_left, (QList<int>{2, 1}));
        form.reset();
        QVERIFY(!m_steps.goBack(1));
        QCOMPARE(m_left.size(), 2);
    }

    void onlyStepsOfTheOpenPageCount() {
        const auto sliding = step(1, 1);
        QVERIFY(!m_steps.goBack(2));
        const auto open = step(2, 2);
        const auto late = step(1, 3);
        QVERIFY(m_steps.goBack(2));
        QCOMPARE(m_left, QList<int>{2});
    }

    void canBeClosedByItsOwnAnswer() {
        std::unique_ptr<BackStep> own;
        own = std::make_unique<BackStep>(m_steps, 1, [&] {
            own.reset();
            m_left << 1;
        });
        QVERIFY(m_steps.goBack(1));
        QCOMPARE(m_left, QList<int>{1});
        QVERIFY(!m_steps.goBack(1));
    }

private:
    std::unique_ptr<BackStep> step(quint64 pageId, int number) {
        return std::make_unique<BackStep>(m_steps, pageId, [this, number] { m_left << number; });
    }

    BackSteps m_steps;
    QList<int> m_left;
};

QTEST_GUILESS_MAIN(BackStepTest)
#include "tst_back-step.moc"
