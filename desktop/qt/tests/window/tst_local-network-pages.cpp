// SPDX-License-Identifier: GPL-3.0-or-later
// The classes behind the pages of the rules and of split DNS, against the fake service.
#include "local-network-controller.h"
#include "private-networks/wifi-name.h"
#include "rule-controller.h"
#include "session-for-tests.h"
#include "split-dns-controller.h"
#include "split-dns-editor-controller.h"

#include <QJsonArray>
#include <QSignalSpy>

using namespace Qt::StringLiterals;
using namespace krtek;
using networks::SplitDnsStep;

namespace {

const QString homeRule = u"00000000-0000-4000-8000-000000000001"_s;
const QString shedRule = u"00000000-0000-4000-8000-000000000002"_s;

void loseTheService(SessionForTests &app) {
    app.service.kill();
    QTRY_VERIFY(app.session.service.contact() != service::ServiceState::Contact::Connected);
}

} // namespace

class LocalNetworkPagesTest : public QObject {
    Q_OBJECT

private slots:
    void switchesTheRules() {
        SessionForTests app(u"rules"_s);
        app::LocalNetworkController page(app.session);
        QVERIFY(page.state().isOn);
        QCOMPARE(page.rules()->rowCount(), 2);
        page.switchRules(false);
        QTRY_VERIFY(!page.state().isOn);
        // Only this asks.
        page.switchRules(true);
        QVERIFY(page.asksToEnable());
        page.cancelEnabling();
        QVERIFY(!page.asksToEnable());
        page.enableRules();
        page.switchRules(true);
        page.enableRules();
        QTRY_VERIFY(page.state().isOn);
        page.setExcludedAppsSkip(false);
        QTRY_VERIFY(!page.state().excludedAppsSkip);
        QVERIFY(!page.allowsLan());
        page.setAllowsLan(true);
        QTRY_VERIFY(page.allowsLan());
    }

    // Two changes from different places don't get in each other's way.
    void savesOneChangeAfterTheOther() {
        SessionForTests app(u"rules"_s);
        app::LocalNetworkController page(app.session);
        app::LocalNetworkController second(app.session);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        page.switchRules(false);
        second.setExcludedAppsSkip(false);
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        app.service.release(u"SetLocalNetworkAccess"_s);
        QTRY_VERIFY(!page.state().isOn && !page.state().excludedAppsSkip);
        QTRY_VERIFY(!app.session.policySaver.isSaving());
        QVERIFY(!page.state().statusIsProblem && !second.state().statusIsProblem);
    }

    void deletesARule() {
        SessionForTests app(u"rules"_s);
        app::LocalNetworkController page(app.session);
        QSignalSpy deleted(&page, &app::LocalNetworkController::ruleDeleted);
        page.askToDelete(shedRule);
        QCOMPARE(page.deletionText(), u"Delete “Shed”?"_s);
        app.service.failNext(u"SetLocalNetworkAccess"_s, u"INVALID_ARGUMENT"_s);
        page.confirmDeletion();
        QTRY_VERIFY(!page.deletionError().isEmpty());
        QVERIFY(page.asksToDelete());
        // The page behind it doesn't repeat that.
        QVERIFY(!page.state().statusIsProblem);
        page.confirmDeletion();
        QTRY_COMPARE(deleted.size(), 1);
        QVERIFY(!page.asksToDelete());
        QTRY_COMPARE(page.rules()->rowCount(), 1);
    }

    // X-42: the row is still there for a moment, because the settings come after the answer.
    void doesNotAskOnceMoreAboutADeletedRule() {
        SessionForTests app(u"rules"_s);
        app::LocalNetworkController page(app.session);
        QSignalSpy deleted(&page, &app::LocalNetworkController::ruleDeleted);
        page.askToDelete(shedRule);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        page.confirmDeletion();
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        // The user doesn't wait for the answer, and then tries again.
        page.cancelDeletion();
        page.askToDelete(shedRule);
        QVERIFY(page.asksToDelete());
        connect(&page, &app::LocalNetworkController::ruleDeleted,
                [&] { page.askToDelete(shedRule); });
        app.service.release(u"SetLocalNetworkAccess"_s);
        QTRY_COMPARE(deleted.size(), 1);
        QVERIFY(!page.asksToDelete());
        QTRY_COMPARE(page.rules()->rowCount(), 1);
        QVERIFY(!page.asksToDelete());
    }

    void addsARuleWithTheConnectedWifi() {
        SessionForTests app(u"rules"_s);
        app.session.navigation.push(Route::LocalNetworkRule);
        app::RuleController page(app.session, app.session.navigation.current());
        QVERIFY(page.isNew());
        auto &form = *page.form();
        form.setName(u"Office"_s);
        form.ranges()->edit(0, u"172.16.1.7/16"_s);
        form.useConnectedWifi();
        QCOMPARE(form.wifiNames()->rowCount(), 1);
        page.save();
        QTRY_VERIFY(page.errorText().endsWith(u"Use 172.16.0.0/16 instead."_s));
        form.ranges()->edit(0, u"172.16.0.0/16"_s);
        page.save();
        QTRY_COMPARE(app.route(), Route::Main);
        QTRY_COMPARE(app.policy().rules.size(), 3);
        const auto rule = app.policy().rules.last();
        QCOMPARE(rule.name, u"Office"_s);
        QCOMPARE(rule.wifiNames, QStringList{*networks::wifiNameFromText(u"Burrow"_s)});
    }

    void editsARuleThatSomebodyElseChangesToo() {
        SessionForTests app(u"rules"_s);
        app.session.navigation.push(Route::LocalNetworkRule, {{u"id"_s, homeRule}});
        app::RuleController page(app.session, app.session.navigation.current());
        QVERIFY(!page.isNew());
        QCOMPARE(page.form()->state().name, u"Home"_s);
        page.form()->setName(u"Mine"_s);
        {
            auto &saver = app.session.policySaver;
            networks::ChangeSession other(saver);
            other.save([](const networks::Policy &policy) {
                auto rule = policy.rules.first();
                rule.name = u"Theirs"_s;
                return networks::prepareRule(policy, policy.rules.first(),
                                             networks::ruleDraft(rule));
            });
            QTRY_COMPARE(app.policy().rules.first().name, u"Theirs"_s);
        }
        page.save();
        QTRY_VERIFY(page.errorText().startsWith(u"This was also changed somewhere else."_s));
        QCOMPARE(page.form()->state().name, u"Mine"_s);
        page.save();
        QTRY_COMPARE(app.policy().rules.first().name, u"Mine"_s);
        QTRY_COMPARE(app.route(), Route::Main);
        // The page still slides away, and has nothing left to ask.
        app.session.navigation.push(Route::Settings);
        QVERIFY(!page.question()->asking());
        QCOMPARE(app.route(), Route::Settings);
    }

    void savesAfterTheServiceCameBack() {
        SessionForTests app(u"rules"_s);
        app.session.navigation.push(Route::LocalNetworkRule, {{u"id"_s, homeRule}});
        app::RuleController page(app.session, app.session.navigation.current());
        page.form()->setName(u"Mine"_s);
        app.service.holdNext(u"SetLocalNetworkAccess"_s);
        page.save();
        waitForCall(app.service, u"SetLocalNetworkAccess"_s);
        app.service.kill();
        QTRY_VERIFY(app.session.service.contact() != service::ServiceState::Contact::Connected);
        QCOMPARE(app.route(), Route::LocalNetworkRule);
        app.service.start(u"rules"_s);
        QTRY_COMPARE_WITH_TIMEOUT(app.policy().rules.first().name, u"Mine"_s, 20'000);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void keepsWhatIsTypedWhenTheServiceGoesAway() {
        SessionForTests app(u"rules"_s);
        const auto &contact = app.session.service;
        using Contact = service::ServiceState::Contact;
        app.session.navigation.push(Route::LocalNetworkRule, {{u"id"_s, homeRule}});
        {
            app::RuleController page(app.session, app.session.navigation.current());
            page.form()->setName(u"Mine"_s);
            app.service.kill();
            QTRY_VERIFY(contact.contact() != Contact::Connected);
            QCOMPARE(app.route(), Route::LocalNetworkRule);
            app.service.start(u"rules"_s);
            QTRY_COMPARE_WITH_TIMEOUT(contact.contact(), Contact::Connected, 20'000);
            QCOMPARE(app.route(), Route::LocalNetworkRule);
            QCOMPARE(page.form()->state().name, u"Mine"_s);
            page.save();
            QTRY_COMPARE(app.policy().rules.first().name, u"Mine"_s);
        }
        // Nothing to lose.
        app.session.navigation.push(Route::LocalNetworkRule, {{u"id"_s, homeRule}});
        const app::RuleController page(app.session, app.session.navigation.current());
        app.service.kill();
        QTRY_COMPARE(app.route(), Route::Launch);
    }

    void leavesAnEditorForARuleThatIsGone() {
        SessionForTests app(u"logged-in"_s);
        app.session.navigation.push(Route::LocalNetworkRule, {{u"id"_s, homeRule}});
        const app::RuleController page(app.session, app.session.navigation.current());
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void setsUpSplitDns() {
        SessionForTests app(u"logged-in"_s);
        app::SplitDnsController page(app.session);
        QCOMPARE(page.step(), SplitDnsStep::NeedsConnection);
        QVERIFY(!page.state().isRepairing);
        page.addRule();
        QCOMPARE(app.route(), Route::LocalNetworkRule);
        app.session.navigation.pop();
        app.changePolicy(
            {{u"rules"_s, QJsonArray{QJsonObject{{u"id"_s, homeRule},
                                                 {u"enabled"_s, true},
                                                 {u"cidrs"_s, QJsonArray{u"192.168.1.0/24"_s}}}}}});
        QCOMPARE(page.step(), SplitDnsStep::Editor);
        QVERIFY(page.turnsOn() && !page.canSave());
        page.form()->domains()->edit(0, u"Home.Arpa"_s);
        page.form()->setResolver(u"192.168.1.1"_s);
        QVERIFY(page.canSave());
        page.save();
        QTRY_COMPARE(page.step(), SplitDnsStep::Summary);
        QVERIFY(page.state().isOn);
        QCOMPARE(page.state().domains, QStringList{u"home.arpa"_s});
        page.switchTo(false);
        QTRY_VERIFY(!page.state().isOn);
    }

    void repairsSplitDnsTogetherWithARule() {
        SessionForTests app(u"split-dns-without-connection"_s);
        app::SplitDnsController page(app.session);
        QCOMPARE(page.step(), SplitDnsStep::NeedsConnection);
        QVERIFY(page.state().isRepairing);
        page.addRule();
        QCOMPARE(page.step(), SplitDnsStep::Rule);
        page.save();
        QVERIFY(!page.errorText().isEmpty());
        page.ruleForm()->ranges()->edit(0, u"192.168.1.0/24"_s);
        QCOMPARE(page.errorText(), QString());
        page.save();
        QCOMPARE(page.step(), SplitDnsStep::Editor);
        QVERIFY(page.savesRule() && page.canSave());
        // Back to the rule and forth again keeps what was typed.
        page.form()->domains()->edit(0, u"lan"_s);
        page.openLocalRules();
        QCOMPARE(page.step(), SplitDnsStep::Rule);
        QCOMPARE(page.ruleForm()->ranges()->texts(), QStringList{u"192.168.1.0/24"_s});
        page.save();
        QCOMPARE(page.form()->domains()->texts(), QStringList{u"lan"_s});
        QCOMPARE(app.policy().rules.size(), 0);
        page.save();
        QTRY_COMPARE(page.step(), SplitDnsStep::Summary);
        QCOMPARE(app.policy().rules.size(), 1);
        QCOMPARE(app.policy().splitDns.suffixes, QStringList{u"lan."_s});
        QCOMPARE(app.route(), Route::Main);
    }

    // Both steps belong together, also when nothing has changed in the one that is open.
    void keepsARepairWhenTheServiceGoesAway() {
        SessionForTests app(u"split-dns-without-connection"_s);
        app.session.navigation.push(Route::SplitDns);
        app::SplitDnsController page(app.session);
        page.addRule();
        page.ruleForm()->ranges()->edit(0, u"192.168.1.0/24"_s);
        page.save();
        page.form()->domains()->edit(0, u"lan"_s);
        page.openLocalRules();
        QCOMPARE(page.step(), SplitDnsStep::Rule);
        loseTheService(app);
        QCOMPARE(app.route(), Route::SplitDns);
        QCOMPARE(page.ruleForm()->ranges()->texts(), QStringList{u"192.168.1.0/24"_s});
        page.save();
        QCOMPARE(page.form()->domains()->texts(), QStringList{u"lan"_s});
    }

    // The fields of the rule are still there for a moment, but nobody can lose them any more.
    void keepsNothingAfterARepair_data() {
        QTest::addColumn<bool>("isSaved");
        QTest::newRow("saved") << true;
        QTest::newRow("discarded") << false;
    }
    void keepsNothingAfterARepair() {
        QFETCH(const bool, isSaved);
        SessionForTests app(u"split-dns-without-connection"_s);
        app.session.navigation.push(Route::SplitDns);
        app::SplitDnsController page(app.session);
        page.addRule();
        page.ruleForm()->ranges()->edit(0, u"192.168.1.0/24"_s);
        page.save();
        if (isSaved) {
            page.save();
        } else {
            page.cancel();
            page.question()->discard();
        }
        QTRY_COMPARE(page.step(), isSaved ? SplitDnsStep::Summary : SplitDnsStep::NeedsConnection);
        loseTheService(app);
        QCOMPARE(app.route(), Route::Launch);
    }

    void leavesARepair() {
        SessionForTests app(u"split-dns-without-connection"_s);
        app::SplitDnsController page(app.session);
        page.addRule();
        page.ruleForm()->setName(u"x"_s);
        page.cancel();
        QVERIFY(page.question()->asking());
        page.question()->discard();
        QCOMPARE(page.step(), SplitDnsStep::NeedsConnection);
        QCOMPARE(app.route(), Route::Main);
    }

    void editsSplitDns() {
        SessionForTests app(u"split-dns-both-ways"_s);
        app::SplitDnsController summary(app.session);
        QCOMPARE(summary.step(), SplitDnsStep::Summary);
        summary.openEditor();
        app::SplitDnsEditorController page(app.session, app.session.navigation.current());
        QVERIFY(!page.turnsOn() && !page.canSave());
        page.form()->choosePath(networks::SplitDnsPath::Tunnel);
        QVERIFY(!page.form()->state().canChooseRule);
        QVERIFY(page.canSave());
        page.save();
        QTRY_COMPARE(app.route(), Route::Main);
        QTRY_COMPARE(app.policy().splitDns.path, networks::SplitDnsPath::Tunnel);
        QVERIFY(!app.policy().splitDns.localRuleId);
    }

    void opensTheEditorForSettingsThatAreNotComplete() {
        SessionForTests app(u"rules"_s);
        app.changePolicy(
            {{u"split_dns"_s, QJsonObject{{u"suffixes"_s, QJsonArray{u"home.arpa"_s}}}}});
        app::SplitDnsController summary(app.session);
        summary.switchTo(true);
        QCOMPARE(app.route(), Route::SplitDnsEditor);
        app::SplitDnsEditorController page(app.session, app.session.navigation.current());
        page.form()->setResolver(u"192.168.1.1"_s);
        QCOMPARE(page.form()->state().rules.size(), 1);
        page.form()->chooseRule(homeRule);
        QVERIFY(page.canSave());
        page.save();
        QTRY_VERIFY(app.policy().splitDns.enabled);
    }

    void changesNothingInSettingsThatItCanNotRead() {
        SessionForTests app(u"unreadable-policy"_s);
        app::LocalNetworkController rules(app.session);
        QVERIFY(!rules.state().canChange && rules.state().statusIsProblem);
        rules.switchRules(false);
        app::SplitDnsController splitDns(app.session);
        QCOMPARE(splitDns.step(), SplitDnsStep::Unavailable);
        splitDns.switchTo(true);
        QVERIFY(waitFor(app.session.client.getSettings()));
        QVERIFY(!app.service.takeCalls().contains(u"SetLocalNetworkAccess"_s));
    }
};

QTEST_MAIN(LocalNetworkPagesTest)
#include "tst_local-network-pages.moc"
