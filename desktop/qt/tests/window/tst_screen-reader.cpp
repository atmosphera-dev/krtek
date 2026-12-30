// SPDX-License-Identifier: GPL-3.0-or-later
// What is seen on a page and what a screen reader is told about it.
#include "every-route.h"
#include "hearing.h"

using namespace Qt::StringLiterals;
using namespace krtek;

class ScreenReaderTest : public QObject {
    Q_OBJECT

private slots:
    void tellsEveryTextOnce_data() {
        QTest::addColumn<QString>("scene");
        for (const char *scene : {"both-connected", "logged-out", "out-of-time", "tunnel-failed",
                                  "split-dns-needs-attention"})
            QTest::newRow(scene) << QString::fromLatin1(scene);
    }

    // Whoever listens learns what others see, and nothing twice.
    void tellsEveryTextOnce() {
        QFETCH(const QString, scene);
        AppForTests app({.scene = scene, .apps = oneApp()});
        QStringList problems;
        for (const auto route : allPages()) {
            if (!openPage(app, route))
                continue;
            settledTexts(app);
            for (const auto &text : unheardTexts(app.window))
                problems << nameOf(route) + u" doesn't tell: "_s + text;
            for (const auto &text : textsHeardTwice(app.window))
                problems << nameOf(route) + u" tells twice: "_s + text;
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join(u'\n')));
    }
};

QTEST_MAIN(ScreenReaderTest)
#include "tst_screen-reader.moc"
