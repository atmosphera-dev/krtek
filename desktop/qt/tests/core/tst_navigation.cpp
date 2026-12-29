// SPDX-License-Identifier: GPL-3.0-or-later
#include "navigation.h"

#include <QSignalSpy>
#include <QTest>

#include <optional>

using namespace Qt::StringLiterals;
using namespace krtek;

class NavigationTest : public QObject {
    Q_OBJECT

private slots:
    void startsOverWithAPageBelow() {
        Navigation navigation;
        navigation.push(Route::Settings);
        navigation.resetAbove(Route::Main, Route::Login, {{QStringLiteral("a"), 1}});
        QCOMPARE(navigation.current().route, Route::Login);
        QCOMPARE(navigation.current().arguments.value(QStringLiteral("a")), 1);
        QCOMPARE(navigation.length(), 2);
        navigation.pop();
        QCOMPARE(navigation.current().route, Route::Main);
    }

    void init() {
        m_navigation.emplace(nullptr, std::chrono::milliseconds(1));
        connect(&*m_navigation, &Navigation::shownChanged, this,
                [this](PageTransition transition) { m_transitions << transition; });
        for (const auto route :
             {Route::Main, Route::Settings, Route::VpnSettings, Route::UserInterfaceSettings})
            m_navigation->push(route);
        finishTransitions();
        m_transitions.clear();
    }

    // The cases of history.spec.ts.
    void startsAtTheFirstPage() {
        const Navigation fresh;
        QCOMPARE(fresh.current().route, Route::Launch);
        QCOMPARE(fresh.shown().route, Route::Launch);
        QCOMPARE(fresh.length(), 1);
        compare(Route::UserInterfaceSettings, 5);
    }

    void pops() {
        m_navigation->pop();
        compare(Route::VpnSettings, 4);
    }

    void doesNotPopTheLastPage() {
        for (int i = 0; i < 4; ++i)
            m_navigation->pop();
        compare(Route::Launch, 1);
        m_navigation->pop();
        compare(Route::Launch, 1);
        m_navigation->popAll();
        compare(Route::Launch, 1);
    }

    void pushes() {
        m_navigation->push(Route::LocalNetworkRule, {{u"id"_s, u"rule-1"_s}});
        compare(Route::LocalNetworkRule, 6);
        QCOMPARE(m_navigation->current().arguments.value(u"id"_s), u"rule-1"_s);
    }

    void forgetsPagesButStaysWhereItIs() {
        m_navigation->forget([](Route route) {
            return route == Route::Settings || route == Route::UserInterfaceSettings;
        });
        compare(Route::UserInterfaceSettings, 4);
        m_navigation->pop();
        QCOMPARE(m_navigation->current().route, Route::VpnSettings);
        m_navigation->pop();
        QCOMPARE(m_navigation->current().route, Route::Main);
    }

    void goesBackToTheFirstPage() {
        m_navigation->popAll();
        compare(Route::Launch, 1);
        QCOMPARE(m_transitions, QList{PageTransition::Pop});
    }

    void resets() {
        m_navigation->reset(Route::VpnSettings);
        compare(Route::VpnSettings, 1);
        QCOMPARE(m_transitions, QList{PageTransition::None});
    }

    void opensThePageAgain() {
        m_navigation->push(Route::SplitDns, {{u"a"_s, 1}});
        finishTransitions();
        const auto before = m_navigation->current();
        m_navigation->rememberScrollPosition(before.id, 20);
        m_transitions.clear();
        m_navigation->renew();
        compare(Route::SplitDns, 6);
        const auto &entry = m_navigation->shown();
        QVERIFY(entry.id != before.id);
        QCOMPARE(entry.arguments, before.arguments);
        QCOMPARE(entry.scrollPosition, 0);
        // Nothing slides, and Back goes the same way as before.
        QCOMPARE(m_transitions, QList{PageTransition::None});
        QCOMPARE(entry.transition, before.transition);
    }

    void letsAnEditorAskBeforeItIsLeft() {
        LeaveQuestion question(m_navigation->leaveGuard());
        question.setState(true, false);
        for (const auto &go : std::initializer_list<std::function<void()>>{
                 [this] { m_navigation->push(Route::SplitTunneling); },
                 [this] { m_navigation->popAll(); },
                 [this] { m_navigation->openFromFrame(Route::Account); },
                 [this] { m_navigation->popOrMain(); }}) {
            question.keepEditing();
            go();
            QVERIFY(question.asking());
            compare(Route::UserInterfaceSettings, 5);
        }
        question.discard();
        compare(Route::VpnSettings, 4);
    }

    void backLeavesAStepInsideOfThePageFirst() {
        const auto pageId = m_navigation->current().id;
        int left = 0;
        std::unique_ptr<BackStep> step;
        step = std::make_unique<BackStep>(m_navigation->backSteps(), pageId, [&] {
            ++left;
            step.reset();
        });
        LeaveQuestion question(m_navigation->leaveGuard());
        question.setState(true, false);
        // What was typed there would be lost too.
        m_navigation->goBack();
        QVERIFY(question.asking());
        QCOMPARE(left, 0);
        question.discard();
        QCOMPARE(left, 1);
        compare(Route::UserInterfaceSettings, 5);
        m_navigation->goBack();
        compare(Route::VpnSettings, 4);
    }

    void otherWaysOutLeaveAPageWithItsStep() {
        const BackStep step(m_navigation->backSteps(), m_navigation->current().id,
                            [] { QFAIL("Only Back is about the step"); });
        m_navigation->openFromFrame(Route::Account);
        compare(Route::Account, 6);
        // The page with the step is not open any more.
        m_navigation->goBack();
        compare(Route::UserInterfaceSettings, 5);
    }

    void doesNotAskWhenThePageCantStay() {
        LeaveQuestion question(m_navigation->leaveGuard());
        question.setState(true, false);
        m_navigation->reset(Route::Launch);
        QVERIFY(!question.asking());
        compare(Route::Launch, 1);
    }

    void goesBackTheWayAPageOpened() {
        m_navigation->push(Route::Account, {}, PageTransition::Show);
        finishTransitions();
        m_navigation->pop();
        QCOMPARE(m_transitions, QList({PageTransition::Show, PageTransition::Dismiss}));
    }

    void opensTheMainPageWhenThereIsNothingBefore() {
        m_navigation->popOrMain();
        compare(Route::VpnSettings, 4);
        finishTransitions();
        m_navigation->reset(Route::Expired);
        finishTransitions();
        m_navigation->popOrMain();
        compare(Route::Main, 1);
        QCOMPARE(m_transitions.last(), PageTransition::Pop);
    }

    void theFrameOpensAPageOnce() {
        m_navigation->openFromFrame(Route::Account);
        m_navigation->openFromFrame(Route::Account);
        compare(Route::Account, 6);
        m_navigation->openFromFrame(Route::Login, {Route::Account});
        compare(Route::Account, 6);
    }

    void leadsToARowOnce() {
        m_navigation->push(Route::VpnSettings,
                           {{u"row"_s, u"mtu-setting"_s}, {u"section"_s, u"dns"_s}});
        const quint64 id = m_navigation->current().id;
        QCOMPARE(m_navigation->takePlace(id), u"mtu-setting"_s);
        QCOMPARE(m_navigation->takePlace(id), QString());
        QCOMPARE(m_navigation->current().arguments, (QVariantMap{{u"section"_s, u"dns"_s}}));
        QCOMPARE(m_navigation->takePlace(id + 1), QString());
    }

    void remembersHowAPageWasLeft() {
        const quint64 id = m_navigation->current().id;
        m_navigation->rememberScrollPosition(id, 120);
        m_navigation->rememberSection(id, u"advanced"_s, true);
        m_navigation->push(Route::PrivacyPolicy);
        QCOMPARE(m_navigation->current().scrollPosition, 0);
        QVERIFY(m_navigation->current().openSections.isEmpty());

        m_navigation->pop();
        QCOMPARE(m_navigation->current().scrollPosition, 120);
        QCOMPARE(m_navigation->current().openSections.value(u"advanced"_s), true);

        // Opened again it is a new page.
        m_navigation->pop();
        m_navigation->push(Route::UserInterfaceSettings);
        QCOMPARE(m_navigation->current().scrollPosition, 0);
        m_navigation->rememberScrollPosition(id, 50);
        QCOMPARE(m_navigation->current().scrollPosition, 0);
    }

    void changesTheScreenOnceMoreAtMost() {
        m_navigation->push(Route::PrivacyPolicy);
        QCOMPARE(m_navigation->shown().route, Route::PrivacyPolicy);
        m_navigation->push(Route::ProblemReport);
        m_navigation->pop();
        m_navigation->push(Route::AppInfo);
        QCOMPARE(m_navigation->current().route, Route::AppInfo);
        QCOMPARE(m_navigation->shown().route, Route::PrivacyPolicy);
        QCOMPARE(m_transitions, QList{PageTransition::Push});

        m_navigation->transitionFinished();
        QCOMPARE(m_navigation->shown().route, Route::AppInfo);
        QCOMPARE(m_transitions.size(), 2);
        m_navigation->transitionFinished();
        QCOMPARE(m_transitions.size(), 2);
    }

    void opensThePageForTheConnection() {
        Navigation navigation;
        QSignalSpy changes(&navigation, &Navigation::shownChanged);
        navigation.setConnectedToDaemon(false);
        QCOMPARE(changes.count(), 0);
        navigation.setConnectedToDaemon(true);
        QCOMPARE(navigation.current().route, Route::Main);
        QCOMPARE(changes.last().first().value<PageTransition>(), PageTransition::Push);
        navigation.transitionFinished();

        navigation.push(Route::Settings);
        navigation.transitionFinished();
        navigation.setConnectedToDaemon(true);
        QCOMPARE(navigation.current().route, Route::Settings);
        navigation.setConnectedToDaemon(false);
        QCOMPARE(navigation.current().route, Route::Launch);
        QCOMPARE(navigation.length(), 1);
        QCOMPARE(changes.last().first().value<PageTransition>(), PageTransition::Dismiss);
    }

    void keepsAPageWhileTheServiceIsAway() {
        Navigation navigation;
        navigation.setConnectedToDaemon(true);
        navigation.push(Route::LocalNetworkRule);
        auto first = navigation.keepPage();
        auto second = navigation.keepPage();
        navigation.setConnectedToDaemon(false);
        first.reset();
        QCOMPARE(navigation.current().route, Route::LocalNetworkRule);
        second.reset();
        QCOMPARE(navigation.current().route, Route::Launch);

        // Back before the page was given up: it stays.
        navigation.setConnectedToDaemon(true);
        navigation.push(Route::LocalNetworkRule);
        auto third = navigation.keepPage();
        navigation.setConnectedToDaemon(false);
        navigation.setConnectedToDaemon(true);
        third.reset();
        QCOMPARE(navigation.current().route, Route::LocalNetworkRule);
    }

    void keepingAPageCanOutliveTheNavigation() {
        std::optional<Navigation> navigation(std::in_place);
        auto kept = navigation->keepPage();
        navigation.reset();
        kept.reset();
    }

    void goesBackToTheFirstPageWhenHidden() {
        m_navigation->setWindowHidden(true);
        QTRY_COMPARE(m_navigation->current().route, Route::Launch);
    }

    void staysWhenTheWindowIsShownAgain() {
        m_navigation->setWindowHidden(true);
        m_navigation->setWindowHidden(false);
        QTest::qWait(20);
        compare(Route::UserInterfaceSettings, 5);
    }

    void asksBeforeItResetsAnEditorThatIsHidden() {
        LeaveQuestion question(m_navigation->leaveGuard());
        question.setState(true, false);
        m_navigation->setWindowHidden(true);
        QTRY_VERIFY(question.asking());
        compare(Route::UserInterfaceSettings, 5);
    }

private:
    void compare(Route route, qsizetype length) const {
        QCOMPARE(m_navigation->current().route, route);
        QCOMPARE(m_navigation->length(), length);
    }

    void finishTransitions() {
        m_navigation->transitionFinished();
        m_navigation->transitionFinished();
    }

    std::optional<Navigation> m_navigation;
    QList<PageTransition> m_transitions;
};

QTEST_GUILESS_MAIN(NavigationTest)
#include "tst_navigation.moc"
