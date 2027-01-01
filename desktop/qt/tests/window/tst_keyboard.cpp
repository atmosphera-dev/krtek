// SPDX-License-Identifier: GPL-3.0-or-later
// Every page without a mouse.
#include "every-route.h"
#include "keyboard.h"

using namespace Qt::StringLiterals;
using namespace krtek;

class KeyboardTest : public QObject {
    Q_OBJECT

private slots:
    void everythingIsReachedWithTheKeyboard_data() {
        QTest::addColumn<QString>("scene");
        for (const char *scene : {"both-connected", "logged-out", "split-dns-needs-attention"})
            QTest::newRow(scene) << QString::fromLatin1(scene);
    }

    void everythingIsReachedWithTheKeyboard() {
        QFETCH(const QString, scene);
        AppForTests app({.scene = scene, .apps = oneApp()});
        app.resize({640, 480});
        QStringList problems;
        for (const auto route : allPages()) {
            if (!openPage(app, route))
                continue;
            settledTexts(app);
            qsizetype reached = 0;
            for (const auto &problem : keyboardProblems(app, reached))
                problems << nameOf(route) + u": "_s + problem;
            // On some there is only text to read.
            if (reached == 0 && hasControls(app))
                problems << nameOf(route) + u": nothing can be reached"_s;
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join(u'\n')));
    }
};

QTEST_MAIN(KeyboardTest)
#include "tst_keyboard.moc"
