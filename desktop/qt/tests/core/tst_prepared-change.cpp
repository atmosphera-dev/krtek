// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/prepared-change.spec.ts.
#include "network-fixtures.h"
#include "private-networks/prepared-change.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;
using Kind = PreparedChange::Kind;

namespace {

const LocalRule rule = localRule();
const Tunnel tunnel = wireGuardTunnel();
const Policy policy = policyWith({rule}, {tunnel});
const PreparedChange conflict{.kind = Kind::Conflict};
const PreparedChange unchanged{.kind = Kind::Unchanged};
const QStringList newRanges{u"10.9.0.0/16"_s};

PreparedChange changeTo(const Policy &policy) {
    return {.kind = Kind::Change, .policy = policy};
}
PreparedChange refused(EditorProblem problem) {
    return {.kind = Kind::Refused, .problem = problem};
}

// Somebody else has turned the tunnel off and renamed the rule.
const Policy newer = with(policy, [](auto &policy) {
    policy.snapshot = 2;
    policy.tunnels.first().enabled = false;
    policy.rules.first().name = u"Changed"_s;
});
const Conditions named{.groups = {{.network = GroupNetwork::Wifi, .wifiName = burrow}}};
const ConditionsDraft conditions = conditionsDraft(named);
const RuleDraft editedRule = with(ruleDraft(rule), [](auto &draft) { draft.name = u"Mine"_s; });
const Tunnel otherTunnel = with(tunnel, [](auto &tunnel) { tunnel.id = otherRuleId; });
const Tunnel importedAgain =
    with(tunnel, [](auto &tunnel) { tunnel.importId = u"second-import"_s; });

const SplitDns splitDns{
    .enabled = true, .suffixes = {u"home."_s}, .resolver = u"192.168.1.1"_s, .localRuleId = ruleId};
const Policy configured = policyWith({rule}, {tunnel}, splitDns);

} // namespace

class PreparedChangeTest : public QObject {
    Q_OBJECT

private slots:
    void savesWhenSomethingElseChangedAndKeepsThat() {
        QCOMPARE(prepareRanges(newer, tunnel, newRanges), changeTo(with(newer, [](auto &policy) {
                     policy.tunnels.first().routedRanges = newRanges;
                 })));
        QCOMPARE(
            prepareConditions(newer, tunnel, conditions),
            changeTo(with(newer, [](auto &policy) { policy.tunnels.first().conditions = named; })));
        const auto otherRule = with(rule, [](auto &rule) {
            rule.id = otherRuleId;
            rule.ranges = {u"10.20.0.0/24"_s};
        });
        const auto withOther = with(newer, [&](auto &policy) { policy.rules = {rule, otherRule}; });
        QCOMPARE(
            prepareRule(withOther, rule, editedRule),
            changeTo(with(withOther, [](auto &policy) { policy.rules.first().name = u"Mine"_s; })));
    }

    void reportsAConflictWhenTheSameThingChanged() {
        const auto withTunnel = [](const auto &edit) {
            return policyWith({rule}, {with(tunnel, edit)});
        };
        QCOMPARE(prepareRanges(
                     withTunnel([](auto &tunnel) { tunnel.routedRanges = {u"10.7.0.0/16"_s}; }),
                     tunnel, newRanges),
                 conflict);
        QCOMPARE(prepareConditions(withTunnel([](auto &tunnel) {
                                       tunnel.conditions.groups = {{.range = u"192.168.1.0/24"_s}};
                                   }),
                                   tunnel, conditions),
                 conflict);
        QCOMPARE(prepareRule(newer, rule, editedRule), conflict);
        QCOMPARE(prepareRule(policyWith({}, {tunnel}), rule, editedRule), conflict);
        // Another tunnel has its own ranges and conditions, even if they look the same.
        for (const Tunnel &other : {otherTunnel, importedAgain}) {
            const auto alike = with(other, [](auto &tunnel) {
                tunnel.conditions = named;
                tunnel.routedRanges = newRanges;
            });
            for (const Tunnel &replacement : {other, alike}) {
                const auto replaced = policyWith({rule}, {replacement});
                QCOMPARE(prepareRanges(replaced, tunnel, newRanges), conflict);
                QCOMPARE(prepareConditions(replaced, tunnel, conditions), conflict);
            }
        }
    }

    // With every change, the service stores each range and domain once and in its own spelling.
    void takesTheSpellingOfTheServiceForNoConflict() {
        const auto doubled = with(rule, [](auto &rule) { rule.ranges << rule.ranges.first(); });
        const auto renamed = with(ruleDraft(doubled), [](auto &draft) { draft.name = u"Mine"_s; });
        const auto change = prepareRule(policy, doubled, renamed);
        QCOMPARE(change.kind, Kind::Change);
        QCOMPARE(change.policy.rules, QList{*ruleFromDraft(renamed)});

        const auto spelled = with(
            configured, [](auto &policy) { policy.splitDns.suffixes = {u".HOME."_s, u"home."_s}; });
        SplitDnsEdit edit = openSplitDnsEdit(spelled);
        edit.draft.domains = {u"home"_s, u"lan"_s};
        QCOMPARE(prepareSplitDns(configured, edit), changeTo(with(configured, [](auto &policy) {
                     policy.splitDns.suffixes = {u"home."_s, u"lan."_s};
                 })));
        const auto theirs =
            with(configured, [](auto &policy) { policy.splitDns.suffixes = {u"other."_s}; });
        QCOMPARE(prepareSplitDns(theirs, edit), conflict);
    }

    void hasNothingToDoWhenItIsAlreadyAsWanted() {
        const auto saved = with(policy, [](auto &policy) {
            policy.rules.first().name = u"Mine"_s;
            policy.tunnels.first().routedRanges = {u"fd00::/8"_s};
            policy.tunnels.first().conditions = named;
        });
        QCOMPARE(prepareRanges(saved, tunnel, {u"FD00:0::/8"_s}), unchanged);
        QCOMPARE(prepareConditions(saved, tunnel, conditions), unchanged);
        QCOMPARE(prepareRule(saved, rule, editedRule), unchanged);
        QCOMPARE(prepareRule(saved, {}, editedRule), unchanged);
        QCOMPARE(prepareRuleDeletion(policyWith({}, {tunnel}), rule), unchanged);
        QCOMPARE(prepareTunnelDeletion(policyWith({rule}), tunnel), unchanged);
    }

    void deletesWhatWasConfirmedAndNothingElse() {
        QCOMPARE(prepareRuleDeletion(newer, rule),
                 changeTo(with(newer, [](auto &policy) { policy.rules.clear(); })));
        QCOMPARE(prepareTunnelDeletion(newer, tunnel), changeTo(newer));
        for (const Tunnel &other : {otherTunnel, importedAgain})
            QCOMPARE(prepareTunnelDeletion(policyWith({rule}, {other}), tunnel), conflict);
    }

    void leavesAloneATunnelThatTookThePlaceOfTheOneThatWasShown() {
        const auto notSaved = refused(EditorProblem::SaveFailed);
        for (const Tunnel &other : {otherTunnel, importedAgain}) {
            const auto replaced = policyWith({rule}, {other});
            QCOMPARE(prepareTunnelSwitch(replaced, tunnel, {.enabled = true}), notSaved);
            QCOMPARE(prepareTunnelSwitch(replaced, tunnel, {.enabled = false}), notSaved);
            const auto off =
                policyWith({rule}, {with(other, [](auto &tunnel) { tunnel.enabled = false; })});
            QCOMPARE(prepareTunnelSwitch(off, tunnel, {.enabled = false}), unchanged);
        }
        const auto without = policyWith({rule});
        QCOMPARE(prepareTunnelSwitch(without, tunnel, {.enabled = true}), notSaved);
        QCOMPARE(prepareTunnelSwitch(without, tunnel, {.enabled = false}), unchanged);
        QCOMPARE(prepareRanges(without, tunnel, newRanges), notSaved);
        QCOMPARE(prepareConditions(without, tunnel, conditions), notSaved);
    }

    void aSwitchChangesOneSetting() {
        QCOMPARE(
            prepareTunnelSwitch(policy, tunnel, {.enabled = false}),
            changeTo(with(policy, [](auto &policy) { policy.tunnels.first().enabled = false; })));
        QCOMPARE(prepareTunnelSwitch(policy, tunnel, {.enabled = true}), unchanged);
        QCOMPARE(prepareTunnelSwitch(policy, tunnel, {.throughMullvad = true}),
                 changeTo(with(
                     policy, [](auto &policy) { policy.tunnels.first().throughMullvad = true; })));
        QCOMPARE(prepareRulesSwitch(policy, true),
                 changeTo(with(policy, [](auto &policy) { policy.enabled = true; })));
        QCOMPARE(prepareExcludedAppsSwitch(policy, false), changeTo(with(policy, [](auto &policy) {
                     policy.skipLocalRulesForExcludedApps = false;
                 })));
    }

    void changesTheRestBesideADamagedRule() {
        const auto damaged = policyWith({rule, rule}, {tunnel});
        QCOMPARE(prepareRulesSwitch(damaged, true),
                 changeTo(with(damaged, [](auto &policy) { policy.enabled = true; })));
        QCOMPARE(prepareRuleDeletion(damaged, rule), changeTo(policyWith({rule}, {tunnel})));
        // Two others have the id now, and neither is the one that was shown.
        const auto renamed = with(rule, [](auto &rule) { rule.name = u"Den"_s; });
        QCOMPARE(prepareRuleDeletion(damaged, renamed), conflict);
        // The one that was shown is gone already, after a try whose answer was lost.
        QCOMPARE(prepareRuleDeletion(policyWith({rule}), renamed, {.withId = 2}), unchanged);
    }

    // The answer to the first try was lost, and the settings show that it has worked.
    void deletesOneOfSeveralEqualRulesOnlyOnce() {
        const auto doubled = with(rule, [](auto &rule) { rule.ranges << rule.ranges.first(); });
        for (const auto &rules :
             {QList{rule, rule}, QList{rule, doubled}, QList{rule, rule, rule}}) {
            const auto asked = copiesOf(rules, rule);
            const auto first = prepareRuleDeletion(policyWith(rules), rule, asked);
            QCOMPARE(first.kind, Kind::Change);
            QCOMPARE(first.policy.rules.size(), rules.size() - 1);
            QCOMPARE(prepareRuleDeletion(first.policy, rule, asked), unchanged);
        }
        // The other one was deleted somewhere else meanwhile.
        const auto edited = with(rule, [](auto &rule) { rule.name = u"Den"_s; });
        QCOMPARE(prepareRuleDeletion(policyWith({rule}), rule, copiesOf({rule, edited}, rule)),
                 changeTo(policyWith({})));
    }

    // The service takes the first rule with the id for split DNS.
    void leavesSplitDnsTheRuleThatItUses() {
        const auto edited = with(rule, [](auto &rule) { rule.name = u"Den"_s; });
        const auto used = with(policyWith({rule, edited}), [](auto &policy) {
            policy.splitDns = {.enabled = true,
                               .suffixes = {u"home."_s},
                               .resolver = u"192.168.1.1"_s,
                               .localRuleId = rule.id};
        });
        const RuleCopies asked = copiesOf(used.rules, rule);
        QCOMPARE(prepareRuleDeletion(used, rule, asked).kind, Kind::Refused);
        QCOMPARE(prepareRuleDeletion(used, edited, asked),
                 changeTo(with(used, [](auto &policy) { policy.rules.removeLast(); })));
        const auto off = with(used, [](auto &policy) { policy.splitDns.enabled = false; });
        QCOMPARE(prepareRuleDeletion(off, rule, asked),
                 changeTo(with(off, [](auto &policy) { policy.rules.removeFirst(); })));
    }

    // It looks like the one that split DNS uses, but the service can't use it.
    void leavesSplitDnsNoDamagedRule() {
        const auto damaged =
            with(rule, [](auto &rule) { rule.ranges = QStringList(33, rule.ranges.first()); });
        const auto used = [](const QList<LocalRule> &rules) {
            return policyWith(rules, {}, splitDns);
        };
        const auto withoutFirst = [](Policy policy) {
            policy.rules.removeFirst();
            return policy;
        };
        const auto remove = [](const Policy &policy, const LocalRule &rule) {
            return prepareRuleDeletion(policy, rule, copiesOf(policy.rules, rule));
        };
        const Policy policy = used({rule, damaged});
        QCOMPARE(remove(policy, rule), refused(EditorProblem::InvalidRule));
        QCOMPARE(remove(policy, damaged), changeTo(used({rule})));
        // One that works as well may take its place, and so may any after a damaged one.
        QCOMPARE(remove(used({rule, rule}), rule), changeTo(used({rule})));
        QCOMPARE(remove(used({damaged, rule}), damaged), changeTo(used({rule})));
        QCOMPARE(remove(used({damaged, damaged}), damaged),
                 changeTo(withoutFirst(used({damaged, damaged}))));
    }

    // The doubles are all that is wrong with it.
    void repairsARuleWithTooManyDoubles() {
        const auto damaged =
            with(rule, [](auto &rule) { rule.ranges = QStringList(33, rule.ranges.first()); });
        QCOMPARE(prepareRule(policyWith({damaged}), damaged, ruleDraft(rule)),
                 changeTo(policyWith({rule})));
        // The service has cleaned it up.
        QCOMPARE(prepareRule(policyWith({rule}), rule, ruleDraft(rule)), unchanged);
    }

    void saysWhenARuleTakesARangeOfTheTunnel() {
        const auto taken =
            with(rule, [](auto &rule) { rule.ranges = {tunnel.routedRanges.first()}; });
        QCOMPARE(prepareRule(policyWith({}, {tunnel}), {}, ruleDraft(taken)),
                 refused(EditorProblem::RangeUsedTwice));
    }

    void turnsOnSplitDnsOnlyWhenItsSettingsAreComplete() {
        const auto off = with(configured, [](auto &policy) { policy.splitDns.enabled = false; });
        QCOMPARE(prepareSplitDnsSwitch(off, true), changeTo(configured));
        QCOMPARE(prepareSplitDnsSwitch(off, false), unchanged);
        const auto incomplete = with(off, [](auto &policy) { policy.splitDns.resolver.reset(); });
        QCOMPARE(prepareSplitDnsSwitch(incomplete, true),
                 refused(EditorProblem::SplitDnsIncomplete));
    }

    void namesWhatHasToBeCorrected() {
        QCOMPARE(prepareRanges(policy, tunnel, {u"0.0.0.0/0"_s}),
                 refused(EditorProblem::DefaultRoute));
        QCOMPARE(prepareRanges(policy, tunnel, {u"192.168.1.0/24"_s}),
                 refused(EditorProblem::RangeIsLocal));
        QCOMPARE(prepareConditions(policy, tunnel, withNewGroup({})),
                 refused(EditorProblem::AnyWithoutRange));
        const auto notLocal =
            with(ruleDraft(rule), [](auto &draft) { draft.ranges = {u"8.8.8.8/32"_s}; });
        QCOMPARE(prepareRule(policy, rule, notLocal), refused(EditorProblem::InvalidRule));
    }

    void closesWithoutSavingWhenNothingChanged() {
        QCOMPARE(prepareRanges(policy, tunnel, {u"10.0.0.0/24"_s}), unchanged);
        QCOMPARE(prepareConditions(policy, tunnel, conditionsDraft(tunnel.conditions)), unchanged);
        QCOMPARE(prepareRule(policy, rule, ruleDraft(rule)), unchanged);
    }

    void savesClearingAllRanges() {
        QCOMPARE(prepareRanges(policy, tunnel, {}), changeTo(with(policy, [](auto &policy) {
                     policy.tunnels.first().routedRanges.clear();
                 })));
    }

    void splitDnsTurnsOnWithTheFirstSave() {
        const auto fresh = policyWith({rule});
        SplitDnsEdit edit = openSplitDnsEdit(fresh);
        QVERIFY(edit.isFresh);
        QVERIFY(!isChanged(edit));
        edit.draft.domains = {u"home"_s};
        edit.draft.resolver = u"192.168.1.1"_s;
        QVERIFY(isChanged(edit));
        QCOMPARE(prepareSplitDns(fresh, edit), changeTo(with(fresh, [](auto &policy) {
                     policy.splitDns = splitDns;
                     policy.splitDns.path = SplitDnsPath::Local;
                 })));
    }

    void splitDnsReportsTheFirstFieldToCorrect() {
        SplitDnsEdit edit = openSplitDnsEdit(configured);
        edit.draft.domains.clear();
        edit.draft.enabled = false;
        QCOMPARE(prepareSplitDns(configured, edit), refused(EditorProblem::MissingDomain));
    }

    void splitDnsDoesNotTakeIncompleteSettingsForSavedOnes() {
        // Without a rule or a tunnel nothing is filled in for the user.
        const auto stored = policyWith({}, {}, {.suffixes = {u"home."_s}});
        SplitDnsEdit edit = openSplitDnsEdit(stored);
        edit.draft.domains = {u"HOME"_s};
        QCOMPARE(prepareSplitDns(stored, edit).kind, Kind::Refused);
    }

    void splitDnsNeedsASecondSaveAfterAConflict() {
        SplitDnsEdit edit = openSplitDnsEdit(configured);
        edit.draft.domains = {u"lan"_s};
        const auto theirs = with(configured, [](auto &policy) {
            policy.snapshot = 2;
            policy.splitDns.suffixes = {u"other."_s};
        });
        QCOMPARE(prepareSplitDns(theirs, edit), conflict);
        const auto second = rebased(edit, theirs);
        QCOMPARE(second.draft, edit.draft);
        QCOMPARE(prepareSplitDns(theirs, second), changeTo(with(theirs, [](auto &policy) {
                     policy.splitDns.suffixes = {u"lan."_s};
                 })));
    }

    void splitDnsOpensWithEverythingThatIsStoredWhenItIsTurnedOn() {
        const auto incomplete = policyWith({rule}, {tunnel}, {.suffixes = {u"home."_s}});
        const auto edit = openSplitDnsEdit(incomplete, true);
        QVERIFY(edit.draft.enabled);
        QCOMPARE(edit.draft.domains, QStringList{u"home"_s});
        QVERIFY(isChanged(edit));
    }

    void splitDnsIsRepairedTogetherWithTheRuleThatItNeeds() {
        const auto lost = policyWith({}, {}, splitDns);
        const auto edit = openSplitDnsEdit(lost, false, rule);
        QVERIFY(isChanged(edit));
        const auto repaired = with(lost, [](auto &policy) {
            policy.rules = {rule};
            policy.splitDns.path = SplitDnsPath::Local;
        });
        QCOMPARE(prepareSplitDns(lost, edit), changeTo(repaired));
        // Saved before, but the answer was lost.
        QCOMPARE(prepareSplitDns(policyWith({rule}, {}, splitDns), edit), changeTo(repaired));
        QCOMPARE(prepareSplitDns(repaired, edit), unchanged);
        // The rule was edited since.
        const auto edited = with(lost, [](auto &policy) {
            policy.snapshot = 2;
            policy.rules = {with(rule, [](auto &rule) { rule.name = u"Other"_s; })};
        });
        QCOMPARE(prepareSplitDns(edited, edit), conflict);
        QCOMPARE(prepareSplitDns(edited, rebased(edit, edited)),
                 changeTo(with(repaired, [](auto &policy) { policy.snapshot = 2; })));
    }
};

QTEST_APPLESS_MAIN(PreparedChangeTest)
#include "tst_prepared-change.moc"
