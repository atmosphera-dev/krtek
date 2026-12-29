// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/policy.spec.ts, and so from Android's LocalNetworkAccessTest and
// LocalRuleMutationsTest.
#include "network-fixtures.h"
#include "private-networks/policy-rules.h"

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
            return policyFault(policyWith({with(boundary, edit)}));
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
        QVERIFY(!policyFault(policyWith(rules)));
        QCOMPARE(policyFault(policyWith(rules + QList{boundary})), PolicyFault::TooManyRules);
        QCOMPARE(policyFault(policyWith({rule, rule})), PolicyFault::DuplicateRule);
    }

    void tellsWhatCanBeDoneWithTheStoredSettings() {
        const SplitDns incomplete{.enabled = true};
        QCOMPARE(policyCondition(false, {}), PolicyCondition::Loading);
        QCOMPARE(policyCondition(true, {}), PolicyCondition::Unreadable);
        QCOMPARE(policyCondition(true, policyWith({})), PolicyCondition::Ready);
        const auto second = with(wireGuardTunnel(), [](auto &tunnel) { tunnel.id = otherRuleId; });
        QCOMPARE(policyCondition(true, policyWith({}, {wireGuardTunnel(), second}, incomplete)),
                 PolicyCondition::Invalid);
        QCOMPARE(policyCondition(true, policyWith({}, {}, incomplete)),
                 PolicyCondition::SplitDnsInvalid);
        QCOMPARE(policyCondition(true, policyWith({rule, rule}, {}, incomplete)),
                 PolicyCondition::Invalid);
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
        QCOMPARE(withoutRule(policyWith({rule, other}), rule.id), policyWith({other}));
        // It is the same one after somebody else has edited it.
        QCOMPARE(withoutRule(policyWith({edited}), rule.id), policyWith({}));
        QCOMPARE(withoutRule(policyWith({other}), rule.id), policyWith({other}));
    }
};

QTEST_APPLESS_MAIN(PolicyRulesTest)
#include "tst_policy-rules.moc"
