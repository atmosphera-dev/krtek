// SPDX-License-Identifier: GPL-3.0-or-later
#include "curves.h"

#include <QTest>

using krtek::ui::Curves;

class CurvesTest : public QObject {
    Q_OBJECT

private slots:
    // The values of a browser for `ease` and `ease-in-out`.
    void movesAsABrowserDoes() {
        const Curves curves;
        const auto isNear = [](const QEasingCurve &curve, double time, double value) {
            return std::abs(curve.valueForProgress(time) - value) < 0.002;
        };
        for (const auto &curve : {curves.ease(), curves.easeInOut()}) {
            QVERIFY(isNear(curve, 0, 0));
            QVERIFY(isNear(curve, 1, 1));
        }
        QVERIFY(isNear(curves.ease(), 0.25, 0.4085));
        QVERIFY(isNear(curves.ease(), 0.5, 0.8024));
        QVERIFY(isNear(curves.easeInOut(), 0.25, 0.1292));
        QVERIFY(isNear(curves.easeInOut(), 0.5, 0.5));
        QVERIFY(isNear(curves.easeInOut(), 0.75, 0.8708));
    }
};

QTEST_GUILESS_MAIN(CurvesTest)
#include "tst_curves.moc"
