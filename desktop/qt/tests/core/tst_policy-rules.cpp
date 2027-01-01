// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/policy.spec.ts, and so from Android's LocalNetworkAccessTest and
// LocalRuleMutationsTest.
#include "network-fixtures.h"
#include "private-networks/policy-rules.h"

#include <QSet>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

const LocalRule rule = localRule();
const LocalRule other = with(localRule(), [](auto &rule) {
    rule.id = otherRuleId;
    rule.name = u"Workshop"_s;
    rule.wifiNames = {shed};
});
const LocalRule edited = with(rule, [](auto &rule) { rule.name = u"Edited"_s; });

// Every way in which one rule can be damaged by hand.
QList<std::pair<PolicyFault, LocalRule>> damagedRules() {
    const auto damaged = [](const auto &edit) {
        LocalRule damaged = with(rule, [](auto &rule) {
            rule.id = u"00000000-0000-0000-0000-000000000007"_s;
            rule.enabled = true;
            rule.ranges = {u"10.7.0.0/16"_s};
        });
        edit(damaged);
        return damaged;
    };
    return {{PolicyFault::DuplicateRule, damaged([](auto &r) { r.id = rule.id; })},
            {PolicyFault::NameTooLong, damaged([](auto &r) { r.name = u"n"_s.repeated(65); })},
            {PolicyFault::TooManyRanges,
             damaged([](auto &r) { r.ranges = QStringList(33, u"10.7.0.0/16"_s); })},
            {PolicyFault::TooManyWifiNames,
             damaged([](auto &r) { r.wifiNames = QStringList(17, burrow); })},
            {PolicyFault::EnabledRuleWithoutRanges, damaged([](auto &r) { r.ranges.clear(); })}};
}

} // namespace

class PolicyRulesTest : public QObject {
    Q_OBJECT

private slots:
    void enforcesTheLimitsAlsoForRulesThatAreOff() {
        const LocalRule boundary{.id = ruleId,
                                 .name = u"\U0001f600"_s.repeated(64),
                                 .ranges = QStringList(32, u"10.0.0.0/8"_s),
                                 .wifiNames = QStringList(16, u"00"_s)};
        const auto fault = [&boundary](const auto &edit) {
            return ruleFault(with(boundary, edit));
        };
        QVERIFY(!fault([](auto &) {}));
        QCOMPARE(fault([](auto &rule) { rule.name = u"\u8239"_s.repeated(65); }),
                 PolicyFault::NameTooLong);
        QCOMPARE(fault([](auto &rule) { rule.ranges << u"10.0.0.0/8"_s; }),
                 PolicyFault::TooManyRanges);
        QCOMPARE(fault([](auto &rule) { rule.wifiNames << u"00"_s; }),
                 PolicyFault::TooManyWifiNames);
        QVERIFY(!fault([](auto &rule) { rule.ranges.clear(); }));
        QCOMPARE(fault([](auto &rule) {
                     rule.ranges.clear();
                     rule.enabled = true;
                 }),
                 PolicyFault::EnabledRuleWithoutRanges);

        QList<LocalRule> rules;
        for (int i = 0; i < 64; ++i)
            rules << with(boundary, [i](auto &rule) { rule.id = QString::number(i); });
        rules << boundary;
        QVERIFY(!ruleFault(rules, 63));
        QCOMPARE(ruleFault(rules, 64), PolicyFault::TooManyRules);
        QVERIFY(!canOnlyBeDeleted(rules, 63) && canOnlyBeDeleted(rules, 64));
        // The id means the first one.
        QVERIFY(!ruleFault({rule, rule}, 0));
        QCOMPARE(ruleFault({rule, rule}, 1), PolicyFault::DuplicateRule);
        QVERIFY(!canOnlyBeDeleted({rule, rule}, 0) && canOnlyBeDeleted({rule, rule}, 1));
    }

    // From "a_damaged_rule_can_stay_or_be_turned_off_deleted_or_repaired" in mullvad-types.
    void letsADamagedRuleStayBeTurnedOffDeletedOrRepaired() {
        for (const auto &[fault, damaged] : damagedRules()) {
            const Policy saved = policyWith({rule, damaged});
            QCOMPARE(ruleFault(saved.rules, 1), fault);
            const auto next = [&saved](const auto &edit) {
                return replacementFault(with(saved, edit), saved);
            };
            QVERIFY(!next([](auto &policy) { policy.enabled = !policy.enabled; }));
            QVERIFY(!next([](auto &policy) { policy.rules[0].name = u"Other"_s; }));
            QVERIFY(!next([](auto &policy) { policy.rules[1].enabled = false; }));
            QVERIFY(!next([](auto &policy) { policy.rules.removeLast(); }));
            QVERIFY(!next([](auto &policy) { policy.rules[1] = other; }));
            // Something else about it is another fault, and there may be no second one.
            QCOMPARE(next([](auto &policy) { policy.rules[0].name = u"n"_s.repeated(65); }),
                     PolicyFault::NameTooLong);
            QCOMPARE(replacementFault(saved, policyWith({rule})), fault);
        }
    }

    void takesNoStoredRuleAsAnExcuseForACopyOfIt() {
        const auto valid = policyWith({rule});
        const auto copied = policyWith({rule, rule});
        QCOMPARE(replacementFault(copied, valid), PolicyFault::DuplicateRule);
        QVERIFY(!replacementFault(copied, copied));
        QCOMPARE(replacementFault(policyWith({rule, rule, rule}), copied),
                 PolicyFault::DuplicateRule);
    }

    void doesNotLockTheRulesWhenSplitDnsIsDamaged() {
        const SplitDns damaged{.enabled = true, .suffixes = {u"*.home"_s}};
        const Policy saved = policyWith({rule}, {}, damaged);
        QVERIFY(isSplitDnsDamaged(saved));
        const auto next = [&saved](const auto &edit) {
            return replacementFault(with(saved, edit), saved);
        };
        QVERIFY(!next([](auto &policy) { policy.rules[0].name = u"Other"_s; }));
        QVERIFY(!next([](auto &policy) { policy.splitDns.enabled = false; }));
        QCOMPARE(next([](auto &policy) { policy.splitDns.suffixes = {u"*.other"_s}; }),
                 PolicyFault::InvalidSplitDns);
        // Settings that were fine can't be broken by another change.
        const Policy fine =
            policyWith({with(rule, [](auto &rule) { rule.ranges = {u"192.168.240.0/24"_s}; })}, {},
                       {.enabled = true,
                        .suffixes = {u"home."_s},
                        .resolver = u"192.168.240.10"_s,
                        .localRuleId = rule.id});
        QVERIFY(!isSplitDnsDamaged(fine));
        QCOMPARE(replacementFault(with(fine, [](auto &policy) { policy.rules.clear(); }), fine),
                 PolicyFault::InvalidSplitDns);
    }

    void saysWhatIsWrongWithTheTunnel() {
        const auto fault = [](const auto &edit) {
            return tunnelFault(policyWith({rule}, {with(wireGuardTunnel(), edit)}));
        };
        QVERIFY(!fault([](auto &) {}));
        for (const auto &range : {u"10.7.1.1/16"_s, u"0.0.0.0/0"_s, u"::/0"_s, u"nonsense"_s})
            QCOMPARE(fault([&range](auto &tunnel) { tunnel.routedRanges = {range}; }),
                     PolicyFault::InvalidRange);
        // Also with a rule that is off, and however it is spelled.
        QCOMPARE(tunnelFault(policyWith(
                     {with(rule,
                           [](auto &rule) {
                               rule.enabled = false;
                               rule.ranges = {u"fd00::/64"_s};
                           })},
                     {with(wireGuardTunnel(),
                           [](auto &tunnel) { tunnel.routedRanges = {u"fd00:0:0::/64"_s}; })})),
                 PolicyFault::RangeUsedTwice);
        // The service doesn't mind a range that is there twice.
        QVERIFY(!fault(
            [](auto &tunnel) { tunnel.routedRanges = {u"10.7.0.0/16"_s, u"10.7.0.0/16"_s}; }));
        const auto conditions = [&fault](const Conditions &conditions) {
            return fault([&conditions](auto &tunnel) { tunnel.conditions = conditions; });
        };
        QVERIFY(!conditions({.enabled = false}));
        using enum GroupNetwork;
        const ConditionGroup named{.network = Wifi, .wifiName = burrow};
        const ConditionGroup range{.range = u"10.0.0.0/8"_s};
        QVERIFY(!conditions({.enabled = true, .groups = {named, range, {.network = Ethernet}}}));
        QCOMPARE(conditions({.enabled = true}), PolicyFault::InvalidConditions);
        for (const QList<ConditionGroup> &damaged :
             {QList{named, named}, QList{ConditionGroup{.range = u"10.0.0.1/8"_s}},
              QList{ConditionGroup{}}, QList{ConditionGroup{.network = Wifi}},
              QList{ConditionGroup{.network = Ethernet, .wifiName = burrow}}})
            QCOMPARE(conditions({.groups = damaged}), PolicyFault::InvalidConditions);
        const auto second = with(wireGuardTunnel(), [](auto &tunnel) { tunnel.id = otherRuleId; });
        QCOMPARE(tunnelFault(policyWith({}, {wireGuardTunnel(), second})),
                 PolicyFault::TooManyTunnels);
    }

    // As in "more_groups_than_allowed_are_kept_and_not_accepted_anew" in mullvad-types: they work, and can stay as they are.
    void takesMoreGroupsThanAllowedOnlyIfTheyAreSaved() {
        const auto withGroups = [](int count) {
            return policyWith({}, {with(wireGuardTunnel(), [count](auto &tunnel) {
                                  tunnel.conditions = {.enabled = true};
                                  for (int i = 0; i < count; ++i)
                                      tunnel.conditions.groups
                                          << ConditionGroup{.range = u"10.4.%1.0/24"_s.arg(i)};
                              })});
        };
        const Policy most = withGroups(maxConditionGroups);
        const Policy more = withGroups(maxConditionGroups + 1);
        QVERIFY(!tunnelFault(more));
        QVERIFY(!replacementFault(most, more));
        QCOMPARE(replacementFault(more, most), PolicyFault::InvalidConditions);
        QCOMPARE(replacementFault(withGroups(maxConditionGroups + 2), more),
                 PolicyFault::InvalidConditions);
        QVERIFY(!replacementFault(with(more, [](auto &policy) { policy.enabled = false; }), more));
    }

    // From "a_damaged_range_hides_no_new_collision" in mullvad-types.
    void hidesNoNewCollisionBehindADamagedRange() {
        const auto local = [](const QString &id, const QString &range) {
            return LocalRule{.id = id, .name = u"Local"_s, .ranges = {range}};
        };
        for (const auto &damaged : {u"10.1.2.3/16"_s, u"10.7.0.0/16"_s}) {
            const Policy saved = policyWith(
                {local(ruleId, u"10.7.0.0/16"_s)}, {with(wireGuardTunnel(), [&](auto &tunnel) {
                    tunnel.enabled = false;
                    tunnel.routedRanges = {damaged, u"192.168.50.0/24"_s};
                })});
            QVERIFY(tunnelFault(saved));
            const auto next = [&](const QString &range) {
                return replacementFault(
                    with(saved, [&](auto &policy) { policy.rules << local(otherRuleId, range); }),
                    saved);
            };
            QVERIFY(!next(u"192.168.60.0/24"_s));
            QCOMPARE(next(u"192.168.50.0/24"_s), PolicyFault::RangeUsedTwice);
            QCOMPARE(next(u"10.1.0.0/16"_s), damaged == u"10.1.2.3/16"
                                                 ? std::optional(PolicyFault::RangeUsedTwice)
                                                 : std::nullopt);
            // It can stay, but the tunnel can't be turned on with it.
            QVERIFY(replacementFault(withTunnel(saved, {.enabled = true}), saved));
        }
    }

    void tellsWhatCanBeDoneWithTheStoredSettings() {
        const SplitDns incomplete{.enabled = true};
        QCOMPARE(policyCondition(false, {}), PolicyCondition::Loading);
        QCOMPARE(policyCondition(true, {}), PolicyCondition::Unreadable);
        QCOMPARE(policyCondition(true, policyWith({})), PolicyCondition::Ready);
        QCOMPARE(policyCondition(true, policyWith({}, {}, incomplete)),
                 PolicyCondition::SplitDnsInvalid);
        // A damaged rule or tunnel doesn't lock the rest.
        QCOMPARE(policyCondition(true, policyWith({rule, rule})), PolicyCondition::Ready);
        for (const auto condition : {PolicyCondition::Ready, PolicyCondition::SplitDnsInvalid})
            QVERIFY(canChangePolicy(condition));
        for (const auto condition : {PolicyCondition::Loading, PolicyCondition::Unreadable})
            QVERIFY(!canChangePolicy(condition));
    }

    void asksForAttentionWhenSplitDnsIsNotWhatWasSetUp() {
        using enum SplitDnsState;
        for (const auto state : {Off, Changing, Active, NotReported}) {
            QVERIFY(!splitDnsNeedsAttention(PolicyCondition::Ready, {state}));
            QVERIFY(splitDnsNeedsAttention(PolicyCondition::Ready, {state, {BlockedDns()}}));
            QVERIFY(splitDnsNeedsAttention(PolicyCondition::SplitDnsInvalid, {state}));
            QVERIFY(splitDnsNeedsAttention(PolicyCondition::Unreadable, {state}));
        }
        QVERIFY(splitDnsNeedsAttention(PolicyCondition::Ready, {PortInUse}));
        QVERIFY(splitDnsNeedsAttention(PolicyCondition::Ready, {Failed}));
    }

    void aTunnelWithoutKeysCanOnlyBeTurnedOff() {
        const Tunnel on = wireGuardTunnel();
        const Tunnel off = with(on, [](auto &tunnel) { tunnel.enabled = false; });
        const TunnelStatus lost{.phase = TunnelPhase::KeysUnavailable};
        QVERIFY(canSwitchTunnel(on, lost));
        QVERIFY(!canSwitchTunnel(off, lost));
        QVERIFY(canSwitchTunnel(off, TunnelStatus()));
        QVERIFY(canSwitchTunnel(off, TunnelStatus{.phase = TunnelPhase::Failed}));
        QVERIFY(canSwitchTunnel(off, {}));
    }

    void changesOnlyWhatWasAskedOfTheTunnel() {
        const auto policy = policyWith({rule}, {wireGuardTunnel()});
        QCOMPARE(withTunnel(policy, {.enabled = false}),
                 with(policy, [](auto &policy) { policy.tunnels.first().enabled = false; }));
        QCOMPARE(withTunnel(policy, {.enabled = true}), policy);
        QCOMPARE(withTunnel(policyWith({}), {.enabled = true}), policyWith({}));
    }

    void keepsTheOrderOfTheRules() {
        const auto policy = policyWith({rule, other});
        QCOMPARE(withRule(policy, rule, edited), policyWith({edited, other}));
    }

    void refusesToEditARuleThatChangedOrIsGone() {
        QVERIFY(!withRule(policyWith({edited}), rule, edited));
        QVERIFY(!withRule(policyWith({other}), rule, edited));
        QVERIFY(!withRule(policyWith({rule, other}), other, edited));
    }

    void addsARuleOnlyWhenItsIdIsFree() {
        QVERIFY(!withRule(policyWith({rule, other}), {}, edited));
        QCOMPARE(withRule(policyWith({other}), {}, edited), policyWith({other, edited}));
    }

    // The name that reads "ff00fe" is a different network.
    void comparesWifiNamesByTheirBytes() {
        const auto named = [](const WifiName &name) {
            return with(rule, [&name](auto &rule) { rule.wifiNames = {name}; });
        };
        QVERIFY(sameRule(named(binaryName), named(binaryName)));
        QVERIFY(!sameRule(named(binaryName), named(u"666630306665"_s)));
    }

    void knowsARuleAgainThatTheServiceHasCleanedUp() {
        const auto twice = with(rule, [](auto &rule) { rule.ranges << rule.ranges; });
        QVERIFY(sameRule(twice, rule));
        QVERIFY(!sameRule(edited, rule));
        QVERIFY(!sameRule({}, rule));
    }

    void deletesOnlyTheRuleThatTheUserWasAskedAbout() {
        QCOMPARE(withoutRule(policyWith({rule, other}), rule), policyWith({other}));
        // It is the same one after somebody else has edited it.
        QCOMPARE(withoutRule(policyWith({edited}), rule), policyWith({}));
        QVERIFY(!withoutRule(policyWith({other}), rule));
    }

    void deletesTheShownOneOfTwoWithTheSameId() {
        QCOMPARE(withoutRule(policyWith({rule, edited}), edited), policyWith({rule}));
        QCOMPARE(withoutRule(policyWith({rule, edited}), rule), policyWith({edited}));
        // Of two that are the same, the one that does nothing.
        QCOMPARE(withoutRule(policyWith({rule, other, rule}), rule), policyWith({rule, other}));
        // None looks like the one that was shown.
        const auto renamed = with(rule, [](auto &rule) { rule.name = u"Den"_s; });
        QVERIFY(!withoutRule(policyWith({rule, edited}), renamed));
        // There were two, and the other one is left after a try whose answer was lost.
        QVERIFY(!withoutRule(policyWith({rule}), edited, true));
        QCOMPARE(withoutRule(policyWith({edited}), edited, true), policyWith({}));
    }

    void replacesTheFirstOfTwoWithTheSameId() {
        QCOMPARE(withRule(policyWith({rule, rule}), rule, edited), policyWith({edited, rule}));
    }

    void namesEachRuleOfAList() {
        const QList<LocalRule> rules{rule, other, rule, edited};
        QSet<QString> keys;
        for (qsizetype i = 0; i < rules.size(); ++i) {
            keys << ruleKey(rules, i);
            QCOMPARE(ruleWithKey(rules, ruleKey(rules, i)), rules[i]);
        }
        QCOMPARE(keys.size(), 4);
        QCOMPARE(ruleKey(rules, 1), other.id);
        // After one of them has gone, no key still means another one.
        const QList<LocalRule> left{rule, other, rule};
        QVERIFY(!keys.contains(ruleKey(left, 0)) && !keys.contains(ruleKey(left, 2)));
        QCOMPARE(ruleKey({rule}, 0), rule.id);
        QVERIFY(!ruleWithKey(rules, u"else"_s));
    }
};

QTEST_APPLESS_MAIN(PolicyRulesTest)
#include "tst_policy-rules.moc"
