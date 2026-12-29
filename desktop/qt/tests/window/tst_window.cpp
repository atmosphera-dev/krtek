// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-for-tests.h"

#include <QFile>

using namespace Qt::StringLiterals;
using namespace krtek;

class WindowTest : public QObject {
    Q_OBJECT

private slots:
    // They are started by hand too, on a computer where somebody uses Krtek.
    void testsLeaveTheSettingsOfTheUserAlone() {
        const QString before = preferencesFolder();
        const auto stored = [&before]() -> std::optional<QByteArray> {
            QFile file(before + u"/gui_settings.json"_s);
            return file.open(QIODevice::ReadOnly) ? std::optional(file.readAll()) : std::nullopt;
        };
        const auto untouched = stored();
        const AppForTests app;
        QVERIFY(QFile::exists(preferencesFolder() + u"/gui_settings.json"_s));
        QVERIFY(preferencesFolder() != before);
        QCOMPARE(stored(), untouched);
    }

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
