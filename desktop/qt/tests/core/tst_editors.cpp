// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/hooks.spec.ts, and "Rule editor" of sessions.spec.ts, which has the
// cases of Android's ConnectedWifiDraftTest.
#include "fake-policy-access.h"
#include "network-fixtures.h"
#include "private-networks/editors.h"

#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;
using namespace std::chrono_literals;

namespace {

const LocalRule rule = localRule();
const Tunnel tunnel = wireGuardTunnel();
const Policy opened = policyWith({rule}, {tunnel});

// Somebody has changed all that an editor can change, and more.
void changeEverything(Policy &policy) {
    policy.rules.first().name = u"Theirs"_s;
    policy.tunnels.first().enabled = false;
    policy.tunnels.first().routedRanges = {u"10.7.0.0/16"_s};
    policy.tunnels.first().conditions.ranges = {u"172.16.0.0/16"_s};
    policy.splitDns.suffixes = {u"theirs."_s};
}

const LocalRule anywhere = with(localRule(), [](auto &rule) { rule.wifiNames.clear(); });

QStringList namesOf(const RuleEditor &editor) {
    const auto rule = ruleFromDraft(editor.draft());
    return rule ? rule->wifiNames : QStringList{u"no rule"_s};
}

SplitDnsDraft localDraft(SplitDnsDraft draft, const QString &domain) {
    draft = withLocalRule(withPath(draft, SplitDnsPath::Local, {}, true), rule.id);
    draft.domains = {domain};
    return withResolver(draft, u"192.168.1.1"_s);
}

} // namespace

class EditorsTest : public QObject {
    Q_OBJECT

private slots:
    void keepsTheEntriesOfEveryEditorAfterAConflictAndThenReplaces() {
        const auto saveTwice = [](Editor &editor, FakePolicyAccess &access) {
            QSignalSpy saved(&editor, &Editor::saved);
            access.meddle(changeEverything);
            const Policy theirs = access.stored;
            editor.save();
            QCOMPARE(editor.problem(), EditorProblem::Conflict);
            QVERIFY(editor.isDirty());
            QCOMPARE(access.stored, theirs);
            QCOMPARE(saved.size(), 0);
            access.show();
            editor.save();
            QCOMPARE(editor.problem(), MaybeProblem());
            QCOMPARE(saved.size(), 1);
            // Nothing is left to lose, also before the page has the new settings.
            QVERIFY(!editor.isDirty());
        };
        const auto expected = [](const auto &edit) {
            Policy policy = opened;
            changeEverything(policy);
            policy.snapshot = 3;
            edit(policy);
            return policy;
        };
        {
            FakePolicyAccess access(opened);
            RangesEditor editor(access, tunnel);
            editor.ranges().edit(0, u"10.9.0.0/16"_s);
            saveTwice(editor, access);
            QCOMPARE(access.stored, expected([](auto &policy) {
                         policy.tunnels.first().routedRanges = {u"10.9.0.0/16"_s};
                     }));
        }
        {
            FakePolicyAccess access(opened);
            ConditionsEditor editor(access, tunnel);
            editor.setDraft(addWifiName(editor.draft(), burrow));
            saveTwice(editor, access);
            QCOMPARE(access.stored, expected([](auto &policy) {
                         policy.tunnels.first().conditions = {.wifiNames = {burrow}};
                     }));
        }
        {
            FakePolicyAccess access(opened);
            RuleEditor editor(access, rule);
            editor.setName(u"Mine"_s);
            saveTwice(editor, access);
            QCOMPARE(access.stored,
                     expected([](auto &policy) { policy.rules.first().name = u"Mine"_s; }));
        }
        {
            FakePolicyAccess access(opened);
            SplitDnsEditor editor(access, opened, openSplitDnsEdit(opened));
            editor.setDraft(localDraft(editor.edit().draft, u"mine"_s));
            saveTwice(editor, access);
            QCOMPARE(access.stored.splitDns.suffixes, QStringList{u"mine."_s});
            QCOMPARE(access.stored.rules.first().name, u"Theirs"_s);
        }
    }

    // The page still has the settings from before.
    void replacesAfterAConflictThatThePageHasNotSeenYet() {
        FakePolicyAccess access(opened);
        RangesEditor editor(access, tunnel);
        editor.ranges().edit(0, u"10.9.0.0/16"_s);
        access.meddle(changeEverything);
        editor.save();
        QCOMPARE(editor.problem(), EditorProblem::Conflict);
        editor.save();
        QCOMPARE(access.stored.tunnels.first().routedRanges, QStringList{u"10.9.0.0/16"_s});
        QVERIFY(!access.stored.tunnels.first().enabled);
    }

    void asksAgainWhenTheOtherChangeWasTakenBackAfterAConflict() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, rule);
        QSignalSpy saved(&editor, &Editor::saved);
        editor.setName(u"Mine"_s);
        access.meddle(changeEverything);
        editor.save();
        access.show();
        // The same rule as before, but newer than the conflict.
        access.meddle([](auto &policy) { policy.rules.first().name = u"Home"_s; });
        access.show();
        editor.setName(u"Theirs"_s);
        editor.save();
        QCOMPARE(editor.problem(), EditorProblem::Conflict);
        QCOMPARE(saved.size(), 0);
        editor.save();
        QCOMPARE(saved.size(), 1);
        QCOMPARE(access.stored.rules.first().name, u"Theirs"_s);
    }

    void addsAnEditedRuleAgainThatWasDeletedMeanwhile() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, rule);
        editor.setName(u"Mine"_s);
        access.meddle([](auto &policy) { policy.rules.clear(); });
        access.show();
        editor.save();
        QCOMPARE(editor.problem(), EditorProblem::Conflict);
        editor.save();
        QCOMPARE(access.stored.rules, QList{with(rule, [](auto &rule) { rule.name = u"Mine"_s; })});
    }

    void keepsThePageWithItsEntriesWhenTheServiceStaysAway() {
        FakePolicyAccess access(opened);
        access.isAway = true;
        access.refusals = {PolicyError::Failed, PolicyError::Failed};
        ChangeSession page(access);
        const auto turnOn = [](const Policy &policy) { return prepareRulesSwitch(policy, true); };
        QVERIFY(page.save(turnOn));
        QCOMPARE(page.problem(), EditorProblem::ServiceAway);
        // There is nothing to lose on this page.
        QCOMPARE(access.keptPages, 0);
        auto editor = std::make_unique<RuleEditor>(access, rule);
        QCOMPARE(access.keptPages, 0);
        // Also before anybody has tried to save.
        editor->setName(u"Mine"_s);
        QCOMPARE(access.keptPages, 1);
        editor->setName(rule.name);
        QCOMPARE(access.keptPages, 0);
        editor->setName(u"Mine"_s);
        editor->save();
        QCOMPARE(editor->problem(), EditorProblem::ServiceAway);
        QCOMPARE(access.keptPages, 1);
        editor->setName(u"Mine too"_s);
        QCOMPARE(editor->problem(), MaybeProblem());
        QCOMPARE(access.keptPages, 1);
        access.isAway = false;
        editor->save();
        QCOMPARE(access.keptPages, 0);
        editor->setName(u"Mine again"_s);
        QCOMPARE(access.keptPages, 1);
        editor.reset();
        QCOMPARE(access.keptPages, 0);
    }

    void makesOneChangeAtATime() {
        FakePolicyAccess access(opened);
        access.holds = true;
        auto page = std::make_unique<ChangeSession>(access);
        const auto turnOn = [](const Policy &policy) { return prepareRulesSwitch(policy, true); };
        QVERIFY(page->save(turnOn));
        QVERIFY(page->isSaving());
        QVERIFY(!page->save(turnOn));
        access.letGo();
        QVERIFY(!page->isSaving());
        QCOMPARE(access.saves, 1);
        // Nobody is left to hear about it.
        access.holds = true;
        page->deleteTunnel(
            [](const Policy &policy) { return prepareTunnelDeletion(policy, tunnel); });
        page.reset();
        access.letGo();
        QVERIFY(access.stored.tunnels.isEmpty());
        FakePolicyAccess unreadable({});
        QVERIFY(!ChangeSession(unreadable).save(turnOn));
    }

    void saysWhatHasToBeCorrected() {
        FakePolicyAccess access(opened);
        RangesEditor editor(access, tunnel);
        QVERIFY(!editor.isDirty());
        editor.ranges().edit(0, u"0.0.0.0/0"_s);
        QVERIFY(editor.isDirty());
        editor.save();
        QCOMPARE(editor.problem(), EditorProblem::DefaultRoute);
        editor.ranges().edit(0, u"10.0.0.0/24"_s);
        QCOMPARE(editor.problem(), MaybeProblem());
        QVERIFY(!editor.isDirty());
        QCOMPARE(access.saves, 0);
    }

    void typedConditionsAreChangesToo() {
        FakePolicyAccess access(opened);
        ConditionsEditor editor(access, tunnel);
        QVERIFY(!editor.isDirty());
        editor.setDraft(withTypedWifiName(editor.draft(), u"Sh"_s));
        QVERIFY(editor.isDirty());
        editor.save();
        QCOMPARE(editor.problem(), EditorProblem::PendingEntry);
    }

    void fillsInTheConnectedNetworkExactlyAndOnlyOnce() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, anywhere);
        editor.fillConnectedWifi(ConnectedWifi(binaryName));
        editor.fillConnectedWifi(ConnectedWifi(binaryName));
        QCOMPARE(namesOf(editor), QStringList{binaryName});
        QVERIFY(editor.isDirty());
    }

    void saysWhyThereIsNoNameAndDoesNotSaveARuleForAnyNetwork() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, anywhere);
        editor.fillConnectedWifi(ConnectedWifi(WifiUnknown::NotOnWifi));
        QCOMPARE(editor.wifiProblem(), WifiRequestProblem::NotOnWifi);
        QVERIFY(!ruleFromDraft(editor.draft()));
        // It isn't waiting for this.
        editor.onConnectedWifi(ConnectedWifi(burrow));
        QVERIFY(!ruleFromDraft(editor.draft()));
    }

    void waitsForANameExplainsADelayAndStillFillsItIn() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, anywhere, 50ms);
        const ConnectedWifi pending = WifiUnknown::Pending;
        editor.fillConnectedWifi({});
        QCOMPARE(editor.wifiProblem(), WifiRequestProblem::Pending);
        editor.setName(u"Renamed"_s);
        editor.onConnectedWifi(pending);
        QTRY_COMPARE(editor.wifiProblem(), WifiRequestProblem::TimedOut);
        editor.onConnectedWifi(ConnectedWifi(burrow));
        QCOMPARE(namesOf(editor), QStringList{burrow});
        QVERIFY(!editor.wifiProblem());

        editor.removeWifiName(editor.draft().wifiNames.first().id);
        editor.fillConnectedWifi(pending);
        editor.onConnectedWifi(ConnectedWifi(WifiUnknown::MultipleWifi));
        QCOMPARE(editor.wifiProblem(), WifiRequestProblem::MultipleWifi);
    }

    void staysOpenForANameThatComesWhileItSaves() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, rule);
        QSignalSpy saved(&editor, &Editor::saved);
        editor.setName(u"Mine"_s);
        editor.fillConnectedWifi({});
        access.holds = true;
        editor.save();
        editor.onConnectedWifi(ConnectedWifi(shed));
        access.letGo();
        QCOMPARE(access.stored.rules.first().wifiNames, QStringList{burrow});
        QCOMPARE(saved.size(), 0);
        QVERIFY(editor.isDirty());
        // What was saved first is no conflict.
        access.show();
        editor.save();
        QCOMPARE(editor.problem(), MaybeProblem());
        QCOMPARE(saved.size(), 1);
        QCOMPARE(access.stored.rules.first().wifiNames, (QStringList{burrow, shed}));
    }

    // What is stored now is what the user would lose changes to.
    void comparesWithWhatWasSavedLast() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, rule);
        editor.setName(u"Mine"_s);
        editor.fillConnectedWifi({});
        access.holds = true;
        editor.save();
        editor.onConnectedWifi(ConnectedWifi(shed));
        access.letGo();
        editor.removeWifiName(editor.draft().wifiNames.last().id);
        QVERIFY(!editor.isDirty());
        editor.setName(rule.name);
        QVERIFY(editor.isDirty());
    }

    void doesNotOverwriteANameThatWasTypedWhileWaiting() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, anywhere, 50ms);
        editor.fillConnectedWifi({});
        editor.typeWifiName(editor.draft().wifiNames.first().id, u"Shed"_s);
        editor.onConnectedWifi(ConnectedWifi(burrow));
        QTest::qWait(100);
        QCOMPARE(namesOf(editor), QStringList{shed});
        QVERIFY(!editor.wifiProblem());
    }

    void hasRoomForSixteenNames() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, anywhere);
        for (int i = 0; i < 16; ++i) {
            QVERIFY(editor.canAddWifiName());
            editor.addWifiName();
            editor.typeWifiName(editor.draft().wifiNames.last().id, QString::number(i));
        }
        QVERIFY(!editor.canAddWifiName());
        editor.fillConnectedWifi(ConnectedWifi(burrow));
        QCOMPARE(editor.wifiProblem(), WifiRequestProblem::TooManyNames);
        QCOMPARE(namesOf(editor).size(), 16);
    }

    void savesANewRuleWithSeveralPastedRanges() {
        FakePolicyAccess access(opened);
        RuleEditor editor(access, {});
        QVERIFY(!editor.isDirty());
        editor.ranges().edit(0, u"10.0.0.1/8"_s);
        editor.save();
        QCOMPARE(editor.problem(), EditorProblem::InvalidRule);
        QCOMPARE(suggestedRuleRange(editor.draft()), u"10.0.0.0/8"_s);
        editor.ranges().edit(0, u"10.0.0.0/8, 172.16.0.0/12"_s);
        editor.save();
        QCOMPARE(access.stored.rules.size(), 2);
        QCOMPARE(access.stored.rules.last().ranges,
                 (QStringList{u"10.0.0.0/8"_s, u"172.16.0.0/12"_s}));
    }

    void setsUpSplitDns() {
        const Policy fresh = policyWith({rule});
        FakePolicyAccess access(fresh);
        SplitDnsEditor editor(access, fresh, openSplitDnsEdit(fresh));
        QVERIFY(!editor.canSave());
        editor.setDraft(with(editor.edit().draft, [](auto &draft) { draft.domains = {u"lan"_s}; }));
        // The server is missing.
        QVERIFY(editor.isDirty());
        QVERIFY(!editor.canSave());
        editor.setDraft(withResolver(editor.edit().draft, u"192.168.1.1"_s));
        QVERIFY(editor.canSave());
        editor.save();
        QVERIFY(access.stored.splitDns.enabled);
        QCOMPARE(access.stored.splitDns.suffixes, QStringList{u"lan."_s});
    }

    void offersANewRuleBeforeItIsSaved() {
        const Policy lost = policyWith({}, {},
                                       {.enabled = true,
                                        .suffixes = {u"home."_s},
                                        .resolver = u"192.168.1.1"_s,
                                        .localRuleId = ruleId});
        FakePolicyAccess access(lost);
        SplitDnsEditor editor(access, lost, openSplitDnsEdit(lost, false, rule));
        QCOMPARE(editor.choices().rules, QList{rule});
        QVERIFY(editor.canSave());
        editor.save();
        QCOMPARE(access.stored.rules, QList{rule});
        QCOMPARE(access.saves, 1);
    }

    void deletesTheTunnelThatTheUserConfirmed() {
        FakePolicyAccess access(opened);
        ChangeSession page(access);
        const auto deletion = [](const Tunnel &confirmed) {
            return [confirmed](const Policy &policy) {
                return prepareTunnelDeletion(policy, confirmed);
            };
        };
        // Another tunnel is not what the user was asked about.
        page.deleteTunnel(
            deletion(with(tunnel, [](auto &tunnel) { tunnel.importId = u"another"_s; })));
        QCOMPARE(deletionError(*page.problem()), DeleteTunnelError::Conflict);
        QCOMPARE(access.deletedFrom, QList<quint64>());
        access.refusals = {policyError(DeleteTunnelError::InUseBySplitDns)};
        page.deleteTunnel(deletion(tunnel));
        QCOMPARE(deletionError(*page.problem()), DeleteTunnelError::InUseBySplitDns);
        // Switched meanwhile, which doesn't matter.
        access.deletedFrom.clear();
        access.meddle([](auto &policy) { policy.tunnels.first().enabled = false; });
        page.deleteTunnel(deletion(tunnel));
        QCOMPARE(page.problem(), MaybeProblem());
        QCOMPARE(access.deletedFrom, (QList<quint64>{1, 2}));
        QVERIFY(access.stored.tunnels.isEmpty());
    }
};

QTEST_GUILESS_MAIN(EditorsTest)
#include "tst_editors.moc"
