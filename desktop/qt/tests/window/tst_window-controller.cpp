// SPDX-License-Identifier: GPL-3.0-or-later
#include "window-controller.h"

#include <QCloseEvent>
#include <QScreen>
#include <QTemporaryDir>
#include <QTest>

#include <optional>

using namespace Qt::StringLiterals;
using namespace krtek;
using krtek::app::WindowController;
using krtek::app::WindowPlacement;

class WindowControllerTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_folder.emplace();
        m_store.emplace(path());
    }

    void cleanup() {
        m_controller.reset();
        m_window.reset();
    }

    void onlyX11LetsTheAppPlaceItsWindow() {
        QCOMPARE(krtek::app::placementOn(u"xcb"_s), WindowPlacement::ByApp);
        QCOMPARE(krtek::app::placementOn(u"wayland"_s), WindowPlacement::ByCompositor);
        QCOMPARE(krtek::app::placementOn(u"wayland-egl"_s), WindowPlacement::ByCompositor);
    }

    void opensTheFirstTime() {
        open(WindowPlacement::ByApp);
        QCOMPARE(m_window->size(), defaultWindowSize);
        QCOMPARE(m_window->minimumSize(), smallestWindowSize);
        // Otherwise it would be in the corner of the screen.
        const QRect window(m_window->framePosition(), m_window->size());
        const QRect screen = m_window->screen()->availableGeometry();
        QCOMPARE(window, fitWindowBounds(windowInTheMiddle(defaultWindowSize, screen), screen));
    }

    void opensTheWayItWasLeft() {
        m_store->save({.size = QSize(700, 500), .position = QPoint(30, 40)});
        open(WindowPlacement::ByApp);
        QCOMPARE(m_window->size(), QSize(700, 500));
        QCOMPARE(m_window->framePosition(), QPoint(30, 40));
    }

    void opensOnTheScreen() {
        m_store->save({.size = QSize(5000, 500), .position = QPoint(-900, 9000)});
        open(WindowPlacement::ByApp);
        const QRect screen = m_window->screen()->availableGeometry();
        QCOMPARE(m_window->width(), screen.width());
        QVERIFY(screen.contains(QRect(m_window->framePosition(), m_window->size())));
    }

    // A click on the icon in the tray.
    void hidesAndComesBack() {
        open(WindowPlacement::ByApp);
        settle();
        QVERIFY(m_controller->isVisible());
        m_controller->toggle();
        QVERIFY(!m_window->isVisible());
        QVERIFY(!m_controller->isVisible());
        m_controller->toggle(u"token"_s);
        QVERIFY(m_window->isVisible());
        // Nobody else may use it.
        QVERIFY(!qEnvironmentVariableIsSet("XDG_ACTIVATION_TOKEN"));

        m_window->showMaximized();
        m_controller->toggle();
        m_controller->toggle();
        QCOMPARE(m_window->windowState(), Qt::WindowMaximized);
        m_window->showMinimized();
        QVERIFY(!m_controller->isVisible());
        m_controller->show();
        QVERIFY(m_controller->isVisible());
        QVERIFY(!(m_window->windowStates() & Qt::WindowMinimized));
        // Nobody sees it, so the first click brings it back.
        m_window->showMinimized();
        m_controller->toggle();
        QVERIFY(m_controller->isVisible());
    }

    // A hidden window has no frame, and its place is counted with it.
    void comesBackWhereItWas_data() {
        QTest::addColumn<bool>("byWindowManager");
        QTest::newRow("from the tray") << false;
        QTest::newRow("closed by the window manager") << true;
    }
    void comesBackWhereItWas() {
        QFETCH(const bool, byWindowManager);
        m_store->save({.size = QSize(700, 500), .position = QPoint(30, 40)});
        open(WindowPlacement::ByApp);
        settle();
        QVERIFY(!m_window->frameMargins().isNull());
        const QRect frame = m_window->frameGeometry();
        QCOMPARE(frame.topLeft(), QPoint(30, 40));
        for (int i = 0; i < 3; ++i) {
            if (byWindowManager)
                m_window->close();
            else
                m_controller->hide();
            QVERIFY(!m_window->isVisible());
            m_controller->show();
            settle();
            QCOMPARE(m_window->frameGeometry(), frame);
        }
        // A change that is saved while the window goes.
        m_window->setFramePosition({50, 60});
        QCoreApplication::processEvents();
        m_window->close();
        QCOMPARE(saved().position, QPoint(50, 60));
    }

    void savesWhatTheUserChanges() {
        open(WindowPlacement::ByApp);
        settle();
        m_window->setFramePosition({20, 30});
        resize({720, 560});
        const WindowState expected{.size = QSize(720, 560), .position = QPoint(20, 30)};
        QTRY_COMPARE(saved(), expected);
    }

    void doesNotSaveBeforeTheUserIsDone() {
        open(WindowPlacement::ByApp);
        settle();
        resize({720, 560});
        QCOMPARE(saved(), WindowState());
    }

    void savesAWaitingChangeWhenHidden() {
        open(WindowPlacement::ByApp);
        settle();
        resize({720, 560});
        m_window->hide();
        QCOMPARE(saved().size, QSize(720, 560));
    }

    void savesAWaitingChangeWhenTheAppEnds() {
        open(WindowPlacement::ByApp);
        settle();
        resize({720, 560});
        m_controller.reset();
        QCOMPARE(saved().size, QSize(720, 560));
    }

    void doesNotSaveTheSizeOfTheScreen() {
        open(WindowPlacement::ByApp);
        settle();
        m_window->showMaximized();
        QTest::qWait(2 * WindowController::saveDelay);
        QCOMPARE(saved(), WindowState());
    }

    void undoesOnceWhatTheSystemDoesToANewWindow() {
        open(WindowPlacement::ByApp);
        resize({800, 676});
        QCOMPARE(m_window->size(), defaultWindowSize);
        // A tiling window manager wins.
        resize({700, 700});
        QCOMPARE(m_window->size(), QSize(700, 700));
        QCOMPARE(saved(), WindowState());
    }

    void takesTheSizeThatACompositorGives() {
        m_store->save({.size = QSize(700, 500), .position = QPoint(30, 40)});
        open(WindowPlacement::ByCompositor);
        QCOMPARE(m_window->size(), QSize(700, 500));
        resize({760, 700});
        settle();
        QCOMPARE(m_window->size(), QSize(760, 700));
        QCOMPARE(saved().size, QSize(700, 500));

        // The position is not known here, so the one of an X11 session stays.
        resize({720, 560});
        const WindowState expected{.size = QSize(720, 560), .position = QPoint(30, 40)};
        QTRY_COMPARE(saved(), expected);
    }

    void aNewScaleIsNotAChangeOfTheUser() {
        m_store->save({.size = QSize(700, 500), .position = QPoint(30, 40)});
        open(WindowPlacement::ByApp);
        settle();
        resize({660, 490});
        QEvent change(QEvent::DevicePixelRatioChange);
        QCoreApplication::sendEvent(&*m_window, &change);
        QCOMPARE(m_window->size(), QSize(700, 500));
        QCOMPARE(saved().size, QSize(700, 500));
    }

private:
    QString path() const { return m_folder->filePath(u"window-state.json"_s); }
    WindowState saved() const { return WindowStateStore(path()).state(); }

    void open(WindowPlacement placement) {
        m_window.emplace();
        m_controller.emplace(*m_window, *m_store, placement);
        m_controller->show();
        QVERIFY(QTest::qWaitForWindowExposed(&*m_window));
    }

    // The controller hears about it with the next events, as on a real screen.
    void resize(QSize size) {
        m_window->resize(size);
        QCoreApplication::processEvents();
    }

    static void settle() { QTest::qWait(WindowController::settleDelay * 3 / 2); }

    std::optional<QTemporaryDir> m_folder;
    std::optional<WindowStateStore> m_store;
    std::optional<QWindow> m_window;
    std::optional<WindowController> m_controller;
};

QTEST_MAIN(WindowControllerTest)
#include "tst_window-controller.moc"
