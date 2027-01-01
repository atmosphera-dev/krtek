// SPDX-License-Identifier: GPL-3.0-or-later
#include "window-state.h"

#include <QJsonDocument>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

constexpr QRect screen{100, 50, 1200, 800};

WindowState parse(const char *contents) {
    return readWindowState(QJsonDocument::fromJson(contents).object());
}

} // namespace

// The cases of window-size.spec.ts.
class WindowStateTest : public QObject {
    Q_OBJECT

private slots:
    void opensInTheMiddle() {
        const QRect screen(100, 50, 1000, 700);
        QCOMPARE(windowInTheMiddle({800, 640}, screen), QRect(200, 80, 800, 640));
    }

    void opensAt800x640AndIsNeverSmallerThan640x480() {
        QCOMPARE(defaultWindowSize, QSize(800, 640));
        QCOMPARE(smallestWindowSize, QSize(640, 480));
    }

    void keepsASizeThatFits() {
        QCOMPARE(fitWindowSize({900, 700}, screen.size()), QSize(900, 700));
    }

    void shrinksToTheScreenButNotBelowTheSmallestWindow() {
        QCOMPARE(fitWindowSize({2000, 1500}, screen.size()), QSize(1200, 800));
        QCOMPARE(fitWindowSize(defaultWindowSize, {600, 400}), smallestWindowSize);
    }

    void bringsAWindowBackOntoTheScreen() {
        QCOMPARE(fitWindowBounds({300, 100, 800, 640}, screen), QRect(300, 100, 800, 640));
        QCOMPARE(fitWindowBounds({5000, 5000, 800, 640}, screen), QRect(500, 210, 800, 640));
        QCOMPARE(fitWindowBounds({-400, 0, 800, 640}, screen), QRect(100, 50, 800, 640));
    }

    void onlySavesWhatTheUserChanges() {
        // The system places a window before it is shown, and decides about its title bar.
        QCOMPARE(reactionToWindowChange(false, false), WindowReaction::Ignore);
        QCOMPARE(reactionToWindowChange(false, true), WindowReaction::Ignore);
        QCOMPARE(reactionToWindowChange(true, true), WindowReaction::Restore);
        QCOMPARE(reactionToWindowChange(true, false), WindowReaction::Save);
    }

    void usesTheDefaultForAnythingThatIsNotASize() {
        for (const auto *contents :
             {"", "{", "null", "[]", "{}", R"({"width":"900","height":700})",
              R"({"width":900.5,"height":700})", R"({"width":1e300,"height":700})"})
            QCOMPARE(parse(contents), WindowState());
    }

    void ignoresAPositionThatIsNotUsable() {
        QCOMPARE(parse(R"({"width":900,"height":700,"position":{"x":1.5,"y":2}})"),
                 WindowState{.size = QSize(900, 700)});
    }

    void doesNotGoBelowTheSmallestWindow() {
        QCOMPARE(parse(R"({"width":320,"height":568})").size, QSize(640, 568));
    }

    void readsBackWhatWasSaved() {
        const QTemporaryDir folder;
        const QString path = folder.filePath(u"window-state.json"_s);
        const WindowState state{.size = QSize(900, 700), .position = QPoint(10, -20)};
        WindowStateStore store(path);
        QCOMPARE(store.state(), WindowState());
        store.save(state);
        QCOMPARE(WindowStateStore(path).state(), state);

        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        QCOMPARE(file.readAll(),
                 QByteArray(R"({"height":700,"position":{"x":10,"y":-20},"width":900})"));
    }

    void keepsThePositionWhereTheSystemDoesNotTellIt() {
        const QTemporaryDir folder;
        const QString path = folder.filePath(u"window-state.json"_s);
        WindowStateStore(path).save({.size = QSize(900, 700), .position = QPoint(10, 20)});
        WindowStateStore(path).save({.size = QSize(700, 500), .position = std::nullopt});
        const WindowState expected{.size = QSize(700, 500), .position = QPoint(10, 20)};
        QCOMPARE(WindowStateStore(path).state(), expected);
    }
};

QTEST_GUILESS_MAIN(WindowStateTest)
#include "tst_window-state.moc"
