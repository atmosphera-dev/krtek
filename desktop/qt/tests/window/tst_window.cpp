// SPDX-License-Identifier: GPL-3.0-or-later
#include "main-window.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

class WindowTest : public QObject {
    Q_OBJECT

private slots:
    void opensAsDesigned() {
        const Catalog catalog;
        Preferences preferences;
        app::Session session(catalog, preferences);
        const app::MainWindow mainWindow(session);
        auto *window = mainWindow.window();
        QVERIFY(window);
        QVERIFY(!window->isVisible());
        window->show();
        QVERIFY(QTest::qWaitForWindowExposed(window));
        QCOMPARE(window->title(), u"Krtek"_s);
        QCOMPARE(window->size(), QSize(800, 640));
        QCOMPARE(window->minimumSize(), QSize(640, 480));
        QCOMPARE(window->grabWindow().pixelColor(0, 0), QColor(0, 0, 0));
    }
};

QTEST_MAIN(WindowTest)
#include "tst_window.moc"
