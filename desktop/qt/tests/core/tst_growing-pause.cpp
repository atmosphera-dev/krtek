// SPDX-License-Identifier: GPL-3.0-or-later
// From the first part of test/unit/try-again.spec.ts.
#include "growing-pause.h"

#include <QTest>

using namespace std::chrono_literals;
using krtek::GrowingPause;

class GrowingPauseTest : public QObject {
    Q_OBJECT

private slots:
    void waitsLongerEachTimeUpToALimit() {
        GrowingPause pause(500ms, 3000ms);
        for (const auto expected : {500ms, 1000ms, 2000ms, 3000ms, 3000ms})
            QCOMPARE(pause.next(), expected);
        QCOMPARE(GrowingPause(10ms, 5ms).next(), 5ms);
    }
};

QTEST_APPLESS_MAIN(GrowingPauseTest)
#include "tst_growing-pause.moc"
