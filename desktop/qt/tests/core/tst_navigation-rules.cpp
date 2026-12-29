// SPDX-License-Identifier: GPL-3.0-or-later
#include "navigation-rules.h"

#include <QMetaEnum>
#include <QTest>

using namespace krtek;

// The cases of shell-navigation.spec.ts and "Navigation base" of mullvad-access.spec.ts.
class NavigationRulesTest : public QObject {
    Q_OBJECT

private slots:
    void pagesSlideOneWayAndBack() {
        const PageOffset place;
        for (const auto transition :
             {PageTransition::Push, PageTransition::Pop, PageTransition::Show,
              PageTransition::Dismiss, PageTransition::None}) {
            // The new page ends in its place, and the old one starts there.
            QCOMPARE(pageSlide(transition, false).to, place);
            QCOMPARE(pageSlide(transition, true).from, place);
            QVERIFY(pageSlide(transition, false).inFront != pageSlide(transition, true).inFront);
        }
        const auto isBackwards = [](PageTransition there, PageTransition back) {
            return pageSlide(there, false).from == pageSlide(back, true).to &&
                   pageSlide(there, true).to == pageSlide(back, false).from;
        };
        QVERIFY(isBackwards(PageTransition::Push, PageTransition::Pop));
        QVERIFY(isBackwards(PageTransition::Show, PageTransition::Dismiss));
        QCOMPARE(pageSlide(PageTransition::Push, false).from, (PageOffset{.x = 1}));
        QCOMPARE(pageSlide(PageTransition::Show, false).from, (PageOffset{.y = 1}));
    }

    void hasABackButtonEverywhereButOnTheFirstPages() {
        const auto routes = QMetaEnum::fromType<Route>();
        QCOMPARE_GT(routes.keyCount(), 40);
        for (int i = 0; i < routes.keyCount(); ++i) {
            const auto route = static_cast<Route>(routes.value(i));
            const bool first = route == Route::Main || route == Route::Launch;
            QVERIFY2(hasBackButton(route) != first, routes.key(i));
        }
    }

    void goesBackWithTheKeys_data() {
        QTest::addColumn<int>("key");
        QTest::addColumn<Qt::KeyboardModifiers>("modifiers");
        QTest::addColumn<bool>("back");
        using Modifiers = Qt::KeyboardModifiers;
        QTest::newRow("Escape") << int(Qt::Key_Escape) << Modifiers() << true;
        QTest::newRow("Alt+Left") << int(Qt::Key_Left) << Modifiers(Qt::AltModifier) << true;
        QTest::newRow("Alt+Left of the number pad")
            << int(Qt::Key_Left) << Modifiers(Qt::AltModifier | Qt::KeypadModifier) << true;
        QTest::newRow("Alt+[") << int(Qt::Key_BracketLeft) << Modifiers(Qt::AltModifier) << true;
        QTest::newRow("Left") << int(Qt::Key_Left) << Modifiers() << false;
        QTest::newRow("Alt+A") << int(Qt::Key_A) << Modifiers(Qt::AltModifier) << false;
    }

    void goesBackWithTheKeys() {
        QFETCH(int, key);
        QFETCH(Qt::KeyboardModifiers, modifiers);
        QFETCH(bool, back);
        QCOMPARE(isBackKey(key, modifiers, false, false, false), back);
    }

    void leavesEscapeToDialogsInputMethodsAndFieldsThatUseIt() {
        QVERIFY(!isBackKey(Qt::Key_Escape, {}, true, false, false));
        QVERIFY(!isBackKey(Qt::Key_Escape, {}, false, true, false));
        QVERIFY(!isBackKey(Qt::Key_Escape, {}, false, false, true));
    }

    void theBaseOnlyDependsOnTheConnection() {
        QCOMPARE(navigationBase(true), Route::Main);
        QCOMPARE(navigationBase(false), Route::Launch);
    }

    void theBaseOpensWhenItChangesButNotOverAPageThatIsKept() {
        QCOMPARE(baseToOpen(Route::Main, Route::Launch, false), Route::Launch);
        QCOMPARE(baseToOpen(Route::Launch, Route::Main, false), Route::Main);
        QCOMPARE(baseToOpen(Route::Main, Route::Launch, true), std::nullopt);
        // Nothing is kept on the launch page, and the service being back always counts.
        QCOMPARE(baseToOpen(Route::Launch, Route::Launch, true), std::nullopt);
        QCOMPARE(baseToOpen(Route::Launch, Route::Main, true), Route::Main);
        QCOMPARE(baseToOpen(Route::Main, Route::Main, true), std::nullopt);
    }

    void pagesThatOpenByStateSlideTheirWay_data() {
        QTest::addColumn<Route>("from");
        QTest::addColumn<Route>("to");
        QTest::addColumn<PageTransition>("transition");
        const auto row = [](Route from, Route to, PageTransition transition) {
            const auto routes = QMetaEnum::fromType<Route>();
            QTest::addRow("%s to %s", routes.valueToKey(int(from)), routes.valueToKey(int(to)))
                << from << to << transition;
        };
        row(Route::Main, Route::Launch, PageTransition::Pop);
        row(Route::Login, Route::Launch, PageTransition::Pop);
        row(Route::Settings, Route::Launch, PageTransition::Dismiss);
        row(Route::Launch, Route::Login, PageTransition::Push);
        row(Route::Main, Route::Login, PageTransition::Pop);
        row(Route::TooManyDevices, Route::Login, PageTransition::Pop);
        row(Route::Account, Route::Login, PageTransition::Dismiss);
        row(Route::Launch, Route::Main, PageTransition::Push);
        row(Route::Login, Route::Main, PageTransition::Pop);
        row(Route::Login, Route::Expired, PageTransition::Push);
        row(Route::Main, Route::Expired, PageTransition::Dismiss);
        row(Route::Expired, Route::TimeAdded, PageTransition::Push);
        row(Route::RedeemVoucher, Route::TimeAdded, PageTransition::Push);
        row(Route::Main, Route::TimeAdded, PageTransition::Dismiss);
        row(Route::Login, Route::TooManyDevices, PageTransition::Push);
        row(Route::Main, Route::TooManyDevices, PageTransition::None);
        row(Route::Main, Route::Settings, PageTransition::None);
    }

    void pagesThatOpenByStateSlideTheirWay() {
        QFETCH(Route, from);
        QFETCH(Route, to);
        QFETCH(PageTransition, transition);
        QCOMPARE(stateTransition(from, to), transition);
    }

    void goingBackIsTheOppositeOfOpening() {
        QCOMPARE(oppositeTransition(PageTransition::Show), PageTransition::Dismiss);
        QCOMPARE(oppositeTransition(PageTransition::Push), PageTransition::Pop);
        QCOMPARE(oppositeTransition(PageTransition::Dismiss), PageTransition::None);
        QCOMPARE(oppositeTransition(PageTransition::Pop), PageTransition::None);
        QCOMPARE(oppositeTransition(PageTransition::None), PageTransition::None);
    }
};

QTEST_APPLESS_MAIN(NavigationRulesTest)
#include "tst_navigation-rules.moc"
