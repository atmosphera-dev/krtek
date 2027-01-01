// SPDX-License-Identifier: GPL-3.0-or-later
// What the pages of the private networks show. From test/unit/private-networks/hooks.spec.ts, "Split DNS
// texts" of texts.spec.ts, and "Auto-switch lists" of wireguard/wireguard-screens.spec.ts.
#include "fake-policy-access.h"
#include "network-fixtures.h"
#include "private-networks/rules-page.h"
#include "private-networks/split-dns-page.h"
#include "private-networks/tunnel-page.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

const Catalog catalog;
const LocalRule rule = localRule();
const Tunnel tunnel = wireGuardTunnel();
const QString unsupported = u"This is not available in this version yet."_s;

QVariantList valuesOf(const QVariantList &options) {
    QVariantList values;
    for (const QVariant &option : options)
        values << option.toMap()[u"value"_s];
    return values;
}

} // namespace

class NetworkPagesTest : public QObject {
    Q_OBJECT

private slots:
    void choosesTheStepOfTheWireGuardPage() {
        using enum WireGuardStep;
        const auto ready = PolicyCondition::Ready;
        QCOMPARE(wireGuardStep({}), Nothing);
        QCOMPARE(wireGuardStep({.condition = ready}), Choices);
        QCOMPARE(wireGuardStep({.condition = ready, .hasTunnel = true}), Tunnel);
        QCOMPARE(wireGuardStep({.condition = PolicyCondition::Unreadable}), Unavailable);
        // Only split DNS is wrong then.
        QCOMPARE(wireGuardStep({.condition = PolicyCondition::SplitDnsInvalid}), Choices);
        QCOMPARE(wireGuardStep({.condition = PolicyCondition::Unreadable, .hasTunnel = true}),
                 Tunnel);
        QCOMPARE(wireGuardStep({.condition = ready, .import = Paste}), Paste);
        QCOMPARE(wireGuardStep({.condition = ready, .hasPreview = true, .import = Paste}), Review);
        // The new tunnel is not here yet, but the choices would be wrong.
        QCOMPARE(wireGuardStep({.condition = ready, .isSaved = true}), Nothing);
        for (const auto step : {Paste, Manual, File, Review})
            QVERIFY(isImportStep(step));
        for (const auto step : {Nothing, Unavailable, Choices, Tunnel})
            QVERIFY(!isImportStep(step));
        QVERIFY(hasKeys(Paste) && hasKeys(Manual) && !hasKeys(File) && !hasKeys(Review));
        QCOMPARE(wireGuardTitle(Review, catalog), u"Import WireGuard"_s);
        QCOMPARE(wireGuardTitle(Paste, catalog), u"WireGuard settings"_s);
    }

    void showsTheTunnelAndWhatCanBeDoneWithIt() {
        TunnelPageInput input{
            .tunnel = tunnel,
            .splitDnsOn = true,
            .status =
                TunnelStatus{.phase = TunnelPhase::Paused,
                             .pauseReason = PauseReason::Group,
                             .pauseGroup = {.network = GroupNetwork::Wifi, .wifiName = burrow}},
        };
        auto page = tunnelPage(input, catalog);
        QCOMPARE(page.status, u"Paused on Burrow"_s);
        QVERIFY(page.isPaused && page.canSwitch && page.canChange && page.canDelete);
        QCOMPARE(page.protocol, u"WireGuard"_s);
        QCOMPARE(page.routedRanges, u"10.0.0.0/24"_s);
        QCOMPARE(page.splitDns, u"On"_s);
        QCOMPARE(page.note, QString());

        input.isBusy = true;
        page = tunnelPage(input, catalog);
        QVERIFY(!page.canSwitch && !page.canChange && !page.canDelete);
        input.isBusy = false;
        input.deletion = Supported::No;
        page = tunnelPage(input, catalog);
        QVERIFY(page.canChange && !page.canDelete);
        QCOMPARE(page.note, unsupported);
        input.condition = PolicyCondition::Unreadable;
        page = tunnelPage(input, catalog);
        QVERIFY(!page.canChange && !page.canSwitch);
        QVERIFY(page.note.contains(u"can’t read your saved WireGuard"_s));
        // Only split DNS is damaged, which its own page says.
        input.condition = PolicyCondition::SplitDnsInvalid;
        page = tunnelPage(input, catalog);
        QVERIFY(page.canChange && page.canSwitch);
        QCOMPARE(page.note, unsupported);
        QCOMPARE(page.splitDns, u"Needs attention"_s);
        // Something in the tunnel is.
        input = {.tunnel = tunnel, .isDamaged = true};
        QCOMPARE(tunnelPage(input, catalog).status,
                 u"A damaged setting keeps this tunnel off. Check its ranges and conditions."_s);
        QVERIFY(tunnelPage(input, catalog).canChange);
        input.tunnel.enabled = false;
        QCOMPARE(tunnelPage(input, catalog).status, u"Off"_s);

        input = {.tunnel = with(tunnel, [](auto &tunnel) { tunnel.enabled = false; }),
                 .status = TunnelStatus{.phase = TunnelPhase::KeysUnavailable}};
        page = tunnelPage(input, catalog);
        QVERIFY(!page.canSwitch && page.canChange);
        input = {.tunnel = tunnel, .local = LocalStatus{.unprotected = Unprotected::Interrupted}};
        page = tunnelPage(input, catalog);
        QVERIFY(page.isUnprotected && page.scopeIsProblem && !page.isPaused);
        QCOMPARE(page.status, u"Not protected"_s);

        // At home nothing of its ranges is blocked, also not what the tunnel can't carry.
        input = {.tunnel = tunnel, .local = LocalStatus{.rangesDirect = true}};
        page = tunnelPage(input, catalog);
        QVERIFY(!page.scopeIsProblem);
        QCOMPARE(page.blockedShown, -1);
        QVERIFY(page.scope.startsWith(u"Traffic to these ranges goes directly"_s));
        input.tunnel.routedRanges = {u"10.9.0.0/16"_s, u"8.8.8.0/24"_s};
        page = tunnelPage(input, catalog);
        QCOMPARE(page.blockedTexts.size(), 2);
        QCOMPARE(page.blockedTexts[page.blockedShown],
                 u"Public addresses stay blocked: 8.8.8.0/24"_s);
        // What the tunnel can't carry counts elsewhere, and there is room for both.
        input.local->rangesDirect = false;
        const auto elsewhere = tunnelPage(input, catalog);
        QCOMPARE(elsewhere.blockedTexts, page.blockedTexts);
        QCOMPARE(
            elsewhere.blockedTexts[elsewhere.blockedShown],
            u"Not in the Allowed IPs of the tunnel, so only blocked: 10.9.0.0/16, 8.8.8.0/24"_s);
        input.local = LocalStatus{.unprotected = Unprotected::Interrupted, .rangesDirect = true};
        QCOMPARE(tunnelPage(input, catalog).blockedShown, elsewhere.blockedShown);
    }

    void reviewsAnImport() {
        ImportState state{.preview = with(importPreview(), [](auto &preview) {
                              preview.dnsSearch = {u"lan"_s};
                              preview.ignored = {{u"Interface"_s, u"Table"_s, 1},
                                                 {u"Interface"_s, u"Table"_s, 2}};
                          })};
        auto page = reviewPage(state, policyWith({}), catalog);
        QCOMPARE(page.endpoint, u"vpn.example.net:51820"_s);
        QCOMPARE(page.dns, u"10.8.0.1, lan"_s);
        QCOMPARE(page.defaultRoutes, QStringList{u"0.0.0.0/0"_s});
        QCOMPARE(page.ignored, u"Table"_s);
        QVERIFY(page.canUseSplitDns && !page.replacesSplitDns);
        page = reviewPage(state, policyWith({}, {}, {.suffixes = {u"home."_s}}), catalog);
        QVERIFY(page.replacesSplitDns);
        state.isSaving = true;
        QVERIFY(!reviewPage(state, policyWith({}), catalog).canUseSplitDns);
        QCOMPARE(reviewPage({}, policyWith({}), catalog), ReviewPage());
    }

    void describesARoutedRange() {
        const auto describe = [](const QString &text) {
            return describeRange(text, {u"10.8.0.0/16"_s}, u"10.8.0.0/24"_s, catalog);
        };
        QCOMPARE(describe(u"10.8.0.0/24"_s).hint, u"Suggested from your tunnel address"_s);
        QCOMPARE(describe(u"10.8.1.0/24"_s), FieldNote());
        QVERIFY(describe(u"10.9.0.0/24"_s).hint.endsWith(u"only blocked: 10.9.0.0/24"_s));
        QVERIFY(describe(u"0.0.0.0/0"_s).problem.startsWith(u"Default routes"_s));
        QCOMPARE(describeRange({}, {}, {}, catalog), FieldNote());
        QCOMPARE(describeRuleRange(u" 10.0.0.0/8 "_s, catalog), FieldNote());
        QVERIFY(!describeRuleRange(u"8.8.8.8/32"_s, catalog).problem.isEmpty());
    }

    void tellsWhatTheConditionsDo() {
        const CurrentNetwork cable{.transport = Transport::Ethernet,
                                   .addresses = {u"192.168.1.40/24"_s}};
        ConditionsInput input{
            .draft = {.enabled = true},
            .tunnel = tunnel,
            .status = TunnelStatus{.phase = TunnelPhase::Connected, .network = cable},
        };
        auto page = conditionsPage(input, catalog);
        QCOMPARE(page.live, u"WireGuard active"_s);
        QCOMPARE(page.future, QString());
        QCOMPARE(conditionsErrorText(input.draft, {}, catalog), u"Add a group."_s);
        QVERIFY(!page.canAddWifi && page.canAddRange);
        QCOMPARE(page.addWifiText, u"Add current Wi-Fi"_s);
        QCOMPARE(page.addRangeText, u"Add current subnet (192.168.1.0/24)"_s);

        input.draft = withGroup(input.draft, *currentSubnetGroup(cable));
        page = conditionsPage(input, catalog);
        QCOMPARE(page.future, u"After saving: WireGuard will pause"_s);
        QVERIFY(!page.canAddRange);
        QCOMPARE(conditionsErrorText(input.draft, {}, catalog), QString());
        // They do nothing while they are off.
        input.draft.enabled = false;
        QCOMPARE(conditionsPage(input, catalog).future, QString());

        // Nobody knows what saving would do on this network.
        input.draft.enabled = true;
        input.observesNetworks = false;
        page = conditionsPage(input, catalog);
        QCOMPARE(page.network, unsupported);
        QCOMPARE(page.future, QString());
        QCOMPARE(conditionsErrorText({}, EditorProblem::Unsupported, catalog), unsupported);
        QCOMPARE(conditionsErrorText({}, EditorProblem::InvalidRule, catalog),
                 u"Not saved. The settings from before still apply."_s);
    }

    void marksTheGroupThatMatchesNow() {
        const CurrentNetwork cable{.transport = Transport::Ethernet,
                                   .addresses = {u"192.168.1.40/24"_s}};
        const ConditionGroup named{
            .network = GroupNetwork::Wifi, .wifiName = burrow, .range = u"192.168.0.0/16"_s};
        const ConditionGroup wired{.network = GroupNetwork::Ethernet, .range = named.range};
        auto draft = conditionsDraft({.enabled = true, .groups = {named, wired}});
        auto rows = groupRows(draft, cable, catalog);
        QCOMPARE(rows.size(), 2);
        QCOMPARE(rows[0].wifiName, u"Burrow"_s);
        QVERIFY(rows[0].hasWifiName && !rows[1].hasWifiName);
        QCOMPARE(rows[0].mark, QString());
        QCOMPARE(rows[1].mark, u"Matches now"_s);
        QVERIFY(!rows[1].markIsProblem && !rows[1].hasProblem);
        QCOMPARE(rows[1].rangePlaceholder, u"Any"_s);
        // They match nothing while they are off.
        draft.enabled = false;
        QCOMPARE(groupRows(draft, cable, catalog)[1].mark, QString());

        draft = withNewGroup(conditionsDraft({.enabled = true, .groups = {wired, wired}}));
        rows = groupRows(draft, cable, catalog);
        QCOMPARE(rows[1].mark, u"Already added"_s);
        QVERIFY(rows[1].markIsProblem && rows[1].hasProblem && !rows[0].hasProblem);
        // Nothing is wrong with what was not typed yet, but it can't be saved.
        QCOMPARE(rows[2].rangeProblem, QString());
        QVERIFY(rows[2].hasProblem);
        QCOMPARE(rows[2].rangePlaceholder, u"192.168.1.0/24"_s);
        draft = withGroupRange(draft, draft.groups[2].id, u"nope"_s);
        QCOMPARE(groupRows(draft, cable, catalog)[2].rangeProblem,
                 u"Enter an IP range like 192.168.1.0/24."_s);
        // A row stays the same one while it is typed in.
        QCOMPARE(groupRows(draft, cable, catalog)[2].key, rows[2].key);
    }

    // A control character is shown as the replacement character, which is a name of its own.
    void tellsNamesApartThatLookTheSame() {
        const auto group = [](const WifiName &name) {
            return ConditionGroup{.network = GroupNetwork::Wifi, .wifiName = name};
        };
        const auto control = group(u"410142"_s);
        const auto replacement = group(u"41efbfbd42"_s);
        const auto draft = conditionsDraft({.groups = {control, replacement}});
        const auto rows = groupRows(draft, {}, catalog);
        QCOMPARE(rows[0].wifiName, rows[1].wifiName);
        QVERIFY(rows[0].key != rows[1].key && !rows[1].hasProblem);
        const auto page = conditionsPage(
            {.draft = conditionsDraft({.groups = {control}}),
             .status = TunnelStatus{.network = CurrentNetwork{.transport = Transport::Wifi,
                                                              .wifiName = replacement.wifiName}}},
            catalog);
        QCOMPARE(page.addWifiText, u"Add current Wi-Fi (%1)"_s.arg(rows[0].wifiName));
        QVERIFY(page.canAddWifi);
    }

    void listsTheRules() {
        const LocalStatus status{
            .observerAvailable = true,
            .forwarding = Forwarding::Active,
            .rules = {{.id = rule.id, .phase = RulePhase::Forwarding}},
            .localGuard = LocalGuard::BestEffort,
        };
        const auto unnamed = with(rule, [](auto &rule) {
            rule.id = otherRuleId;
            rule.name.clear();
        });
        QCOMPARE(ruleRows(policyWith({rule, unnamed}), status, catalog),
                 (QList<RuleRow>{
                     {rule.id, u"Home"_s, u"192.168.1.0/24"_s, u"Wi-Fi: Burrow"_s, u"Forwarding"_s},
                     {otherRuleId, u"Unnamed rule"_s, u"192.168.1.0/24"_s, u"Wi-Fi: Burrow"_s,
                      u"Waiting for rule status"_s}}));
        QCOMPARE(deleteRuleText(unnamed, catalog), u"Delete “Unnamed rule”?"_s);
        // One without its range, and a second one with its id.
        const auto empty = with(rule, [](auto &rule) { rule.ranges.clear(); });
        const auto rows = ruleRows(policyWith({empty, rule}), status, catalog);
        QCOMPARE(rows[0].status, u"Damaged, so it is off. Edit or delete it."_s);
        QCOMPARE(rows[1].status, u"Damaged, so it is off. Delete it."_s);
        QVERIFY(rows[0].canEdit && !rows[1].canEdit);
        QVERIFY(rows[0].key != rows[1].key);
        auto page = rulesPage({.policy = policyWith({rule}), .status = status}, catalog);
        QVERIFY(page.canChange && !page.isEmpty && !page.statusIsProblem && page.hasGuard);
        QVERIFY(page.status.startsWith(u"Local rules are ready"_s));
        QVERIFY(page.guard.startsWith(u"Best effort"_s));
        page = rulesPage({.policy = policyWith({}), .problem = EditorProblem::SaveFailed}, catalog);
        QVERIFY(page.isEmpty && page.statusIsProblem && !page.hasGuard);
        QCOMPARE(page.status, u"Not saved. The settings from before still apply."_s);
    }

    void doesNotOfferToChangeSettingsThatItCanNotRead() {
        const auto page = rulesPage({.condition = PolicyCondition::Unreadable}, catalog);
        QVERIFY(!page.canChange && !page.isEmpty && page.statusIsProblem);
        QVERIFY(page.status.contains(u"can’t read your saved WireGuard"_s));
        const auto splitDns = splitDnsPage({.condition = PolicyCondition::Unreadable}, catalog);
        QVERIFY(splitDns.warning.contains(u"can’t read your saved WireGuard"_s));
    }

    void showsARuleWhileItIsEdited() {
        FakePolicyAccess access(policyWith({}));
        RuleEditor editor(access, rule);
        editor.fillConnectedWifi(ConnectedWifi(WifiUnknown::NotOnWifi));
        const auto page = rulePage(editor, catalog);
        QCOMPARE(page.name, u"Home"_s);
        QVERIFY(page.isEnabled && page.canAddWifiName);
        QCOMPARE(page.wifiText, u"Not connected to Wi-Fi"_s);
        const auto address =
            with(editor.draft(), [](auto &draft) { draft.ranges = {u"192.168.1.42/24"_s}; });
        const auto text = [&address](const MaybeProblem &problem, bool canSave = true) {
            return ruleErrorText(address, problem, canSave,
                                 canSave ? PolicyCondition::Ready : PolicyCondition::Unreadable,
                                 catalog);
        };
        QCOMPARE(text({}), QString());
        QVERIFY(text(EditorProblem::InvalidRule)
                    .endsWith(u"Wi-Fi names. Use 192.168.1.0/24 instead."_s));
        QCOMPARE(text(EditorProblem::SaveFailed),
                 u"Not saved. The settings from before still apply."_s);
        QVERIFY(text({}, false).contains(u"can’t read your saved WireGuard"_s));
    }

    void showsSplitDns() {
        const SplitDns stored{.enabled = true,
                              .suffixes = {u"home.arpa."_s},
                              .resolver = u"192.168.1.1"_s,
                              .localRuleId = ruleId,
                              .path = SplitDnsPath::Local};
        const auto policy = policyWith({rule}, {}, stored);
        SplitDnsInput input{.policy = policy};
        auto page = splitDnsPage(input, catalog);
        QVERIFY(page.isOn && page.canSwitch && !page.statusIsProblem);
        QCOMPARE(page.domains, QStringList{u"home.arpa"_s});
        QCOMPARE(page.path, u"Local network directly"_s);
        QCOMPARE(page.rule, u"Home - Wi-Fi: Burrow"_s);
        QCOMPARE(page.status, u"Used on Wi-Fi: Burrow"_s);
        input.report.state = SplitDnsState::Changing;
        QCOMPARE(splitDnsPage(input, catalog).status, u"Changing"_s);
        QVERIFY(!splitDnsPage(input, catalog).statusIsProblem);
        input.report.state = SplitDnsState::Failed;
        QVERIFY(splitDnsPage(input, catalog).statusIsProblem);
        input.problem = EditorProblem::SaveFailed;
        QCOMPARE(splitDnsPage(input, catalog).status,
                 u"Not saved. The settings from before still apply."_s);

        const auto broken = policyWith({rule}, {}, {.enabled = true, .suffixes = {u"home."_s}});
        const auto condition = policyCondition(true, broken);
        QCOMPARE(condition, PolicyCondition::SplitDnsInvalid);
        page = splitDnsPage({.condition = condition, .policy = broken}, catalog);
        QVERIFY(page.warning.endsWith(u"Edit them to fix this."_s) && !page.canSwitch);
    }

    void saysAtTheServerWhoIsAsked() {
        const SplitDns stored{.enabled = true,
                              .suffixes = {u"home.arpa."_s},
                              .resolver = u"10.8.0.1"_s,
                              .tunnel = SplitDns::Tunnel{tunnel.id},
                              .path = SplitDnsPath::Tunnel};
        SplitDnsInput input{.policy = policyWith({rule}, {tunnel}, stored)};
        const auto note = [&input] { return splitDnsPage(input, catalog).resolverNote; };
        const QString tunnelOnly = u"Only asked through WireGuard."_s;
        QCOMPARE(note(), tunnelOnly);
        input.report.answers = SplitDnsAnswers{SplitDnsWay::WireGuard, {u"10.8.0.1"_s}};
        QCOMPARE(note(), tunnelOnly);
        input.isTunnelConnected = true;
        QCOMPARE(note(), u"Asked now: 10.8.0.1, through WireGuard"_s);
        // Also while something is wrong with other servers.
        input.report.state = SplitDnsState::Active;
        input.report.blocked = {{BlockedDnsReason::OneLabel, u"home"_s}};
        input.report.answers = SplitDnsAnswers{SplitDnsWay::ThisNetwork, {u"10.4.10.53"_s}};
        QCOMPARE(note(), u"Asked now: 10.4.10.53, this network\u2019s DNS server"_s);
        QVERIFY(splitDnsPage(input, catalog).status.startsWith(u"On, but a DNS server"_s));
        input.policy->splitDns.enabled = false;
        QCOMPARE(note(), tunnelOnly);
        input.policy->splitDns.path = SplitDnsPath::Local;
        QCOMPARE(note(), QString());
    }

    void choosesTheStepOfTheSplitDnsPage() {
        using enum SplitDnsStep;
        const auto ready = PolicyCondition::Ready;
        const SplitDns stored{.suffixes = {u"home."_s}};
        QCOMPARE(splitDnsStep(PolicyCondition::Loading, {}), Nothing);
        QCOMPARE(splitDnsStep(PolicyCondition::Unreadable, {}), Unavailable);
        QCOMPARE(splitDnsStep(ready, policyWith({})), NeedsConnection);
        QCOMPARE(splitDnsStep(PolicyCondition::SplitDnsInvalid, policyWith({}, {}, stored)),
                 NeedsConnection);
        QCOMPARE(splitDnsStep(ready, policyWith({rule})), Editor);
        QCOMPARE(splitDnsStep(ready, policyWith({rule}, {}, stored)), Summary);
        QCOMPARE(splitDnsStep(PolicyCondition::SplitDnsInvalid, policyWith({rule}, {}, stored)),
                 Summary);
    }

    void describesTheFieldsOfSplitDns() {
        auto draft = splitDnsDraft({.enabled = true,
                                    .suffixes = {u"home.arpa."_s},
                                    .resolver = u"192.168.1.1"_s,
                                    .localRuleId = ruleId});
        const auto off = dnsTunnel(with(tunnel, [](auto &tunnel) { tunnel.enabled = false; }));
        const auto automatic = withPath(draft, SplitDnsPath::Automatic, off, true);
        auto fields = splitDnsFields(automatic, {.rules = {rule}, .tunnel = off}, catalog);
        QCOMPARE(fields.path, int(SplitDnsPath::Automatic));
        QCOMPARE(fields.pathHelp, u"Use the local network at home and WireGuard when away."_s);
        QCOMPARE(valuesOf(fields.paths),
                 (QVariantList{int(SplitDnsPath::Automatic), int(SplitDnsPath::Tunnel),
                               int(SplitDnsPath::Local)}));
        QCOMPARE(fields.notes,
                 QStringList{u"WireGuard is off. Away from home, these domains have no answer."_s});
        QVERIFY(fields.hasRules && fields.canChooseRule && !fields.offersLocalRules);
        QCOMPARE(fields.rule, rule.id);
        QCOMPARE(fields.rules.first().toMap()[u"text"_s], u"Home - Wi-Fi: Burrow"_s);
        QCOMPARE(describeDomain(draft, u"home.arpa"_s, catalog),
                 (FieldNote{{}, u"Includes subdomains, like nas.home.arpa."_s}));
        QCOMPARE(describeDomain(draft, u"a b"_s, catalog).problem,
                 u"Enter a domain, like home.arpa."_s);

        fields =
            splitDnsFields(automatic, {.rules = {rule}, .tunnel = off, .isImport = true}, catalog);
        QCOMPARE(fields.paths.size(), 2);

        // What it used is gone.
        QVERIFY(fields.resolverHint.startsWith(u"Enter the IP address"_s));
        draft.path = SplitDnsPath::Tunnel;
        QCOMPARE(splitDnsFields(draft, {}, catalog).resolverHint,
                 u"Only asked through WireGuard."_s);
        draft.tunnelId = otherRuleId;
        fields = splitDnsFields(draft, {.rules = {rule}}, catalog);
        QVERIFY(!fields.path.isValid() && !fields.rule.isValid() && !fields.canChooseRule);
        QCOMPARE(fields.pathPlaceholder, u"WireGuard tunnel"_s);
        QCOMPARE(fields.notes, QStringList{u"Choose a WireGuard tunnel."_s});

        draft = withResolver(withPath(draft, SplitDnsPath::Local, {}, true), u"10.0.0.1"_s);
        fields = splitDnsFields(draft, {.rules = {rule}}, catalog);
        QVERIFY(fields.hasRules && !fields.canChooseRule && fields.offersLocalRules);
        QCOMPARE(fields.notes, QStringList{u"No local rule includes this IP."_s});
        QVERIFY(
            !splitDnsFields(draft, {.rules = {rule}, .isImport = true}, catalog).offersLocalRules);
    }
};

QTEST_GUILESS_MAIN(NetworkPagesTest)
#include "tst_network-pages.moc"
