// SPDX-License-Identifier: GPL-3.0-or-later
#include "run-app.h"

#include <QQmlApplicationEngine>
#include <QQuickWindow>
#include <QTest>

using namespace Qt::StringLiterals;

class WindowTest : public QObject {
    Q_OBJECT

private slots:
    void opensAsDesigned() {
        QQmlApplicationEngine engine;
        auto *window = krtek::app::openWindow(engine);
        QVERIFY(window);
        QVERIFY(!window->isVisible());
        window->show();
        QVERIFY(QTest::qWaitForWindowExposed(window));
        QCOMPARE(window->title(), u"Krtek"_s);
        QCOMPARE(window->size(), QSize(800, 640));
        QCOMPARE(window->minimumSize(), QSize(640, 480));

        const QImage picture = window->grabWindow();
        QCOMPARE(picture.size(), window->size() * window->devicePixelRatio());
        QCOMPARE(picture.pixelColor(0, 0), QColor(0, 0, 0));
        QCOMPARE(picture.pixelColor(picture.width() / 2, picture.height() / 2), QColor(0, 0, 0));
    }
};

QTEST_MAIN(WindowTest)
#include "tst_window.moc"
