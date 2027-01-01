// SPDX-License-Identifier: GPL-3.0-or-later
#include "dropdown-state.h"

#include <QMouseEvent>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::ui::DropdownState;

class DropdownStateTest : public QObject {
    Q_OBJECT

private slots:
    void aHeldKeyDoesNotChooseAgainAndAgain_data() {
        QTest::addColumn<int>("key");
        QTest::newRow("Return") << int(Qt::Key_Return);
        QTest::newRow("Enter") << int(Qt::Key_Enter);
        QTest::newRow("Space") << int(Qt::Key_Space);
    }
    void aHeldKeyDoesNotChooseAgainAndAgain() {
        QFETCH(int, key);
        DropdownState state;
        state.setOptions({QVariantMap{{u"value"_s, 1}}, QVariantMap{{u"value"_s, 2}}});
        const QSignalSpy chosen(&state, &DropdownState::chosen);
        QVERIFY(state.press(key, false));
        QVERIFY(state.isOpen());
        for (int i = 0; i < 3; ++i)
            QVERIFY(state.press(key, true));
        QVERIFY(state.isOpen());
        QCOMPARE(chosen.size(), 0);
        QVERIFY(state.press(key, false));
        QCOMPARE(chosen.size(), 1);
    }

    void aHeldArrowGoesOn() {
        DropdownState state;
        state.setOptions({QVariantMap{{u"value"_s, 1}}, QVariantMap{{u"value"_s, 2}},
                          QVariantMap{{u"value"_s, 3}}});
        state.show();
        QVERIFY(state.press(Qt::Key_Down, true));
        QVERIFY(state.press(Qt::Key_Down, true));
        QCOMPARE(state.highlighted(), 2);
    }

    void onlyAPointerThatMovesChooses() {
        DropdownState state;
        state.setOptions({QVariantMap{{u"value"_s, 1}}, QVariantMap{{u"value"_s, 2}},
                          QVariantMap{{u"value"_s, 3}}});
        QQuickWindow window;
        state.setWindow(&window);
        const auto move = [&window] {
            QMouseEvent event(QEvent::MouseMove, QPointF(5, 5), QPointF(5, 5), Qt::NoButton,
                              Qt::NoButton, Qt::NoModifier);
            QCoreApplication::sendEvent(&window, &event);
        };
        state.press(Qt::Key_Return, false);
        state.pointAt(1);
        QCOMPARE(state.highlighted(), 0);
        move();
        state.pointAt(1);
        QCOMPARE(state.highlighted(), 1);
        // The options move under it.
        state.press(Qt::Key_End, false);
        state.pointAt(1);
        QCOMPARE(state.highlighted(), 2);
        // Another window has nothing to do with it any more.
        state.setWindow(nullptr);
        move();
        state.pointAt(1);
        QCOMPARE(state.highlighted(), 2);
    }
};

QTEST_MAIN(DropdownStateTest)
#include "tst_dropdown-state.moc"
