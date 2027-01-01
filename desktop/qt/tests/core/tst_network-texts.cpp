// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/private-networks/texts.spec.ts, and what is said about an import in
// wireguard/wireguard-screens.spec.ts.
#include "network-fixtures.h"
#include "private-networks/editor-texts.h"
#include "private-networks/import-texts.h"
#include "private-networks/rule-texts.h"
#include "private-networks/split-dns-texts.h"
#include "private-networks/tunnel-texts.h"

#include <QMetaEnum>
#include <QRegularExpression>
#include <QSet>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::networks;
using namespace krtek::networks::fixtures;

namespace {

const Catalog catalog;
const CurrentNetwork wifi{
    .transport = Transport::Wifi, .wifiName = burrow, .addresses = {u"192.168.1.23/24"_s}};
const CurrentNetwork ethernet{.transport = Transport::Ethernet,
                              .addresses = {u"192.168.1.40/24"_s}};
const Tunnel tunnel = with(wireGuardTunnel(), [](auto &tunnel) {
    tunnel.conditions = {.enabled = true,
                         .groups = {{.network = GroupNetwork::Wifi, .wifiName = burrow},
                                    {.range = u"10.20.0.0/24"_s}}};
});
const Tunnel tunnelOff = with(tunnel, [](auto &tunnel) { tunnel.enabled = false; });
const TunnelStatus paused{.phase = TunnelPhase::Paused,
                          .pauseReason = PauseReason::Group,
                          .pauseGroup = {.network = GroupNetwork::Wifi, .wifiName = burrow}};
const TunnelStatus connected{.phase = TunnelPhase::Connected, .lastHandshake = 1};
const LocalRule rule = localRule();

QString statusText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                   const TunnelSurroundings &surroundings = {
                       .now = QDateTime::fromSecsSinceEpoch(0)}) {
    return tunnelStatusText(tunnel, status, surroundings, catalog);
}

LocalStatus localStatus(Forwarding forwarding) {
    return {.revision = 1, .observerAvailable = true, .forwarding = forwarding};
}

// Each value of an enum has a text of its own, except those that `shared` counts.
template <typename Value, typename Text> void checkTexts(Text text, int shared = 0) {
    const auto values = QMetaEnum::fromType<Value>();
    QSet<QString> texts;
    for (int i = 0; i < values.keyCount(); ++i) {
        const QString said = text(Value(values.value(i)));
        QVERIFY2(!said.isEmpty(), values.key(i));
        texts << said;
    }
    QCOMPARE(texts.size(), values.keyCount() - shared);
}

} // namespace

class NetworkTextsTest : public QObject {
    Q_OBJECT

private slots:
    void describesTheTunnelAsInTheMocks() {
        const auto after = [](qint64 seconds) {
            return statusText(tunnel, connected,
                              {.now = QDateTime::fromSecsSinceEpoch(1 + seconds)});
        };
        QCOMPARE(after(7), u"Connected. Last handshake 7 s ago"_s);
        QCOMPARE(after(119), u"Connected. Last handshake 1 min ago"_s);
        QCOMPARE(after(7200), u"Connected. Last handshake 2 h ago"_s);
        // The clocks are the same, but a second can start in between.
        QCOMPARE(after(-1), u"Connected. Last handshake 0 s ago"_s);
        QCOMPARE(statusText(tunnel, paused), u"Paused on Burrow"_s);
        QCOMPARE(statusText(tunnel, TunnelStatus{.phase = TunnelPhase::WaitingForMullvad}),
                 u"Waiting for Mullvad"_s);
        QCOMPARE(statusText(tunnelOff, paused), u"Off"_s);
        const TunnelStatus damaged{.phase = TunnelPhase::KeysUnavailable};
        for (const Tunnel &each : {tunnel, tunnelOff})
            QCOMPARE(
                statusText(each, damaged),
                u"The keys of this tunnel are gone or damaged. Import the configuration again."_s);
        // It is asked for again.
        QCOMPARE(statusText(tunnel, {}), u"Connecting..."_s);
        QCOMPARE(statusText(tunnel, TunnelStatus()), u"Connecting..."_s);
    }

    void saysWhyTheTunnelDoesNotConnect() {
        const auto text = [](TunnelPhase phase, TunnelProblem problem) {
            return statusText(tunnel, TunnelStatus{.phase = phase, .problem = problem});
        };
        using enum TunnelProblem;
        QCOMPARE(text(TunnelPhase::Connecting, None), u"Connecting..."_s);
        QCOMPARE(text(TunnelPhase::Failed, None), u"Can’t start the tunnel. Krtek keeps trying."_s);
        const QList<std::pair<TunnelProblem, QString>> texts{
            {KeysUnreadable, u"The keys of this tunnel can’t be read now. Krtek keeps trying."_s},
            {ServerNotFound, u"The server’s name was not found. Krtek keeps trying."_s},
            {NoNetwork, u"There is no network. Krtek keeps trying."_s},
            {NoAnswer, u"No answer from the server. Krtek keeps trying."_s},
            {SystemRefused, u"The system refused the tunnel. Krtek keeps trying."_s},
            {ConfigurationUnusable,
             u"This configuration can’t be used here. Krtek keeps trying."_s},
            {MullvadNotConnected, u"Waiting for Mullvad"_s}};
        for (const auto &[problem, expected] : texts) {
            QCOMPARE(text(TunnelPhase::Connecting, problem), expected);
            QCOMPARE(text(TunnelPhase::Failed, problem), expected);
            // It says nothing about a tunnel that is off, connected or gone for good.
            QCOMPARE(statusText(tunnelOff,
                                TunnelStatus{.phase = TunnelPhase::Failed, .problem = problem}),
                     u"Off"_s);
            QVERIFY(text(TunnelPhase::KeysUnavailable, problem)
                        .startsWith(u"The keys of this tunnel are gone"_s));
        }
    }

    void saysWhyItWaitsWhenTheServiceKnowsNoNetworks() {
        const TunnelStatus waiting{.phase = TunnelPhase::WaitingForNetwork};
        QCOMPARE(statusText(tunnel, waiting), u"Waiting for network"_s);
        QCOMPARE(statusText(tunnel, waiting, {.observesNetworks = false}),
                 u"Waiting. Conditions are not available yet."_s);
    }

    void doesNotCallATunnelConnectedWhileItsRangesAreNotProtected() {
        QCOMPARE(statusText(tunnel, connected, {.isUnprotected = true}), u"Not protected"_s);
        QCOMPARE(statusText(tunnelOff, connected, {.isUnprotected = true}), u"Off"_s);
    }

    void saysWhereTheRangesGoWithoutTheTunnel() {
        const auto text = [](const LocalStatus &status) {
            return tunnelScopeText(status, catalog);
        };
        QVERIFY(tunnelScopeText({}, catalog).endsWith(u"its traffic is blocked."_s));
        QVERIFY(text({}).endsWith(u"its traffic is blocked."_s));
        QCOMPARE(text({.rangesDirect = true}), u"Traffic to these ranges goes directly over this "
                                               "network, not through WireGuard."_s);
        // Then nobody can tell where it goes.
        QVERIFY(text({.unprotected = Unprotected::Interrupted, .rangesDirect = true})
                    .startsWith(u"Not protected"_s));
    }

    void namesTheRangesThatAreOnlyBlocked() {
        const auto text = [](const QStringList &ranges) {
            return blockedRangesText(ranges, {u"192.168.0.0/16"_s, u"fd60::/64"_s}, catalog);
        };
        QCOMPARE(text({u"192.168.50.0/24"_s}), QString());
        QCOMPARE(
            text({u"192.168.50.0/24"_s, u"10.1.0.0/16"_s, u"fd50::/64"_s}),
            u"Not in the Allowed IPs of the tunnel, so only blocked: 10.1.0.0/16, fd50::/64"_s);
        // 48 pieces are left of it.
        static const QRegularExpression fourAndMore(u": (\\S+, ){4}\\.\\.\\.$"_s);
        QVERIFY(text({u"fd60::/16"_s}).contains(fourAndMore));
    }

    void namesWhatItIsPausedOn() {
        const auto text = [](const TunnelStatus &status) { return pausedText(status, catalog); };
        TunnelStatus status{.phase = TunnelPhase::Paused};
        QCOMPARE(text(status), u"Paused on this network"_s);
        status.pauseReason = PauseReason::NoMatch;
        status.network = ethernet;
        QCOMPARE(text(status), u"Paused on this network"_s);
        status.network = CurrentNetwork{.transport = Transport::Cellular};
        QCOMPARE(text(status), u"Paused on cellular"_s);
        status.network = wifi;
        QCOMPARE(text(status), u"Paused on Burrow"_s);
        status.pauseReason = PauseReason::Group;
        status.pauseGroup = {.range = u"10.20.0.0/24"_s};
        QCOMPARE(text(status), u"Paused on 10.20.0.0/24"_s);
        status.pauseGroup.network = GroupNetwork::Ethernet;
        QCOMPARE(text(status), u"Paused on Ethernet, 10.20.0.0/24"_s);
        status.pauseGroup.network = GroupNetwork::AnyWifi;
        QCOMPARE(text(status), u"Paused on Wi-Fi, 10.20.0.0/24"_s);
        status.pauseGroup = {
            .network = GroupNetwork::Wifi, .wifiName = shed, .range = u"10.0.0.0/8"_s};
        QCOMPARE(text(status), u"Paused on Shed, 10.0.0.0/8"_s);
        QCOMPARE(text(connected), QString());
        QCOMPARE(pausedText({}, catalog), QString());
    }

    void summarizesTheConditions() {
        const auto text = [](const Tunnel &tunnel, const TunnelStatus &status) {
            return conditionsText(tunnel, status, catalog);
        };
        const TunnelStatus connecting{.phase = TunnelPhase::Connecting};
        QCOMPARE(text(tunnel, connected), u"Active / 2 conditions"_s);
        QVERIFY(!isPausedByConditions(tunnel, connected));
        QCOMPARE(text(tunnel, paused), u"Paused on Burrow"_s);
        QVERIFY(isPausedByConditions(tunnel, paused));
        QCOMPARE(text(tunnel, connecting), u"2 conditions"_s);
        QCOMPARE(text(tunnelOff, paused), u"WireGuard off"_s);
        QVERIFY(!isPausedByConditions(tunnelOff, paused));
        const auto without = with(tunnel, [](auto &tunnel) { tunnel.conditions.enabled = false; });
        QCOMPARE(text(without, paused), u"Off"_s);
        const auto one = with(tunnel, [](auto &tunnel) { tunnel.conditions.groups.removeLast(); });
        QCOMPARE(text(one, connecting), u"1 condition"_s);
    }

    void tellsWhatHappensOnThisNetworkNowAndAfterSaving() {
        QCOMPARE(currentNetworkText(wifi, catalog), u"Currently on Burrow (192.168.1.23/24)"_s);
        QCOMPARE(currentNetworkText(ethernet, catalog),
                 u"Currently on Ethernet (192.168.1.40/24)"_s);
        QCOMPARE(currentNetworkText(CurrentNetwork(), catalog), u"Currently on this network"_s);
        QCOMPARE(currentNetworkText({}, catalog), u"Waiting for network"_s);
        const auto onWifi = previewConditions(tunnel.conditions, wifi);
        const auto onEthernet = previewConditions(tunnel.conditions, ethernet);
        QCOMPARE(liveConditionsText(tunnel, paused, onWifi, catalog), u"WireGuard paused"_s);
        QCOMPARE(liveConditionsText(tunnel, connected, onEthernet, catalog),
                 u"No match / WireGuard active"_s);
        QCOMPARE(liveConditionsText(tunnelOff, {}, {.match = NetworkMatch::Unknown}, catalog),
                 u"Could not check this network / WireGuard off"_s);
        const auto future = [](const ConditionsPreview &preview, const Tunnel &tunnel,
                               TunnelPhase phase = TunnelPhase::Inactive) {
            return futureConditionsText(preview, tunnel, TunnelStatus{.phase = phase}, catalog);
        };
        QCOMPARE(future(onWifi, tunnel), u"After saving: WireGuard will pause"_s);
        QCOMPARE(future(onEthernet, tunnel), u"After saving: WireGuard will connect"_s);
        QCOMPARE(future(onEthernet, tunnel, TunnelPhase::WaitingForMullvad),
                 u"After saving: Waiting for Mullvad"_s);
        const auto inside = with(tunnel, [](auto &tunnel) { tunnel.throughMullvad = true; });
        QCOMPARE(future(onEthernet, inside),
                 u"After saving: WireGuard can connect through Mullvad"_s);
    }

    void saysWhatIsMissingBeforeRulesCanWork() {
        const auto off = [](const Policy &policy) {
            return forwardingText(policy, localStatus(Forwarding::Off), catalog);
        };
        const auto on = [](const QList<LocalRule> &rules) {
            return with(policyWith(rules), [](auto &policy) { policy.enabled = true; });
        };
        QVERIFY(off(policyWith({rule})).startsWith(u"Local delivery is off. Turn on"_s));
        QCOMPARE(off(on({})), u"Add a rule to start local delivery."_s);
        QCOMPARE(off(on({with(rule, [](auto &rule) { rule.enabled = false; })})),
                 u"Enable a rule to start local delivery."_s);
        QCOMPARE(off(on({rule})), u"Local delivery is off."_s);
    }

    void promisesNothingThatTheServiceHasNotReported() {
        const auto policy = policyWith({rule});
        const auto none = localStatus(Forwarding::NotAvailable);
        const QString unavailable = u"Local forwarding is not available in this version yet."_s;
        QCOMPARE(forwardingText(policy, {}, catalog), QString());
        QCOMPARE(forwardingText(policy, none, catalog), unavailable);
        QVERIFY(enableRulesText(none, catalog).contains(unavailable));
        // A status that is missing or can't be read says nothing about the version.
        QCOMPARE(forwardingText(policy, localStatus(Forwarding::Unknown), catalog), QString());
        for (const auto &status :
             {std::optional<LocalStatus>(), std::optional(localStatus(Forwarding::Unknown))})
            QVERIFY(!enableRulesText(status, catalog).contains(unavailable));
        const QString promise = enableRulesText(localStatus(Forwarding::Off), catalog);
        QVERIFY(promise.startsWith(u"Krtek delivers "_s));
        QVERIFY(promise.contains(u"\n\nWhile Mullvad is disconnected"_s));
        QCOMPARE(ruleStateText({}, catalog), u"Waiting for rule status"_s);
        QCOMPARE(ruleStateText(RuleStatus{.phase = RulePhase::Forwarding}, catalog),
                 u"Forwarding"_s);
        checkTexts<RuleInactive>([](RuleInactive reason) {
            return ruleStateText(RuleStatus{.reason = reason}, catalog);
        });
    }

    void saysWhenLeavingANetworkIsOnlyNoticedAfterwards() {
        for (const auto guard : {LocalGuard::NotReported, LocalGuard::Closed, LocalGuard::System})
            QCOMPARE(localGuardText(guard, catalog), QString());
        QVERIFY(localGuardText(LocalGuard::BestEffort, catalog)
                    .startsWith(u"Best effort: this system"_s));
        QVERIFY(localGuardText(LocalGuard::SeveralCables, catalog)
                    .startsWith(u"Best effort: with several cables"_s));
    }

    void saysFirstThatRangesAreNotProtected() {
        using enum Forwarding;
        for (const auto forwarding : {NotAvailable, Off, Active, Paused, Failed, Unknown}) {
            LocalStatus status = localStatus(forwarding);
            status.unprotected = Unprotected::Interrupted;
            QCOMPARE(forwardingText(policyWith({rule}), status, catalog), unprotectedText(catalog));
        }
    }

    void labelsARuleByItsNameAndNetwork() {
        QCOMPARE(ruleLabel(rule, catalog), u"Home - Wi-Fi: Burrow"_s);
        const LocalRule anywhere;
        QCOMPARE(ruleLabel(anywhere, catalog), u"Unnamed rule - Any Wi-Fi or wired network"_s);
        QCOMPARE(splitDnsUsedOnText(rule, catalog), u"Used on Wi-Fi: Burrow"_s);
        QCOMPARE(splitDnsUsedOnText(anywhere, catalog), u"Used on any Wi-Fi or wired network"_s);
    }

    void saysWhatKeepsSplitDnsFromBeingUsed() {
        using enum SplitDnsState;
        QVERIFY(splitDnsStateText({PortInUse}, catalog)
                    .endsWith(u"uses port 53, so system DNS is unchanged"_s));
        QVERIFY(splitDnsStateText({SplitDnsState::Failed}, catalog)
                    .startsWith(u"Failed, trying again"_s));
        QCOMPARE(splitDnsStateText({Changing}, catalog), u"Changing"_s);
        for (const auto state : {Off, Active, NotReported})
            QCOMPARE(splitDnsStateText({state}, catalog), QString());
        const auto row = [](PolicyCondition condition, bool on, SplitDnsState state) {
            return splitDnsRowText(condition, on, {state}, catalog);
        };
        QCOMPARE(row(PolicyCondition::SplitDnsInvalid, true, NotReported), u"Needs attention"_s);
        QCOMPARE(row(PolicyCondition::Ready, true, SplitDnsState::Failed), u"Needs attention"_s);
        QCOMPARE(row(PolicyCondition::Ready, true, Active), u"On"_s);
        QCOMPARE(row(PolicyCondition::Ready, false, Off), u"Off"_s);
    }

    void saysWhoIsAskedForTheNames() {
        const auto text = [](SplitDnsWay way, const QStringList &servers, bool isConnected) {
            return splitDnsAskedText(SplitDnsAnswers{way, servers}, isConnected, catalog);
        };
        QCOMPARE(text(SplitDnsWay::ThisNetwork, {u"10.4.10.53"_s, u"10.4.10.54"_s}, false),
                 u"Asked now: 10.4.10.53, 10.4.10.54, this network\u2019s DNS server"_s);
        QCOMPARE(text(SplitDnsWay::WireGuard, {u"10.4.200.53"_s}, true),
                 u"Asked now: 10.4.200.53, through WireGuard"_s);
        // It can't answer before the tunnel is connected.
        QCOMPARE(text(SplitDnsWay::WireGuard, {u"10.4.200.53"_s}, false), QString());
        QCOMPARE(text(SplitDnsWay::LocalRule, {u"192.168.1.1"_s}, false),
                 u"Asked now: 192.168.1.1, over the local rule"_s);
        QCOMPARE(text(SplitDnsWay::LikeOtherNames, {}, false),
                 u"Like other domains: no private DNS server here"_s);
        QCOMPARE(text(SplitDnsWay::Nobody, {}, true), QString());
        QCOMPARE(splitDnsAskedText({}, true, catalog), QString());
    }

    void saysWhyADnsServerIsBlocked() {
        const QList<std::pair<BlockedDns, QString>> texts{
            {{BlockedDnsReason::SameDomain, u"lab.home.arpa"_s},
             u"On, but a DNS server is blocked: it is also set for lab.home.arpa"_s},
            {{BlockedDnsReason::OneLabel, u"nas"_s},
             u"On, but a DNS server is blocked: ResolveUnicastSingleLabel=yes would send it \"nas\""_s},
            {{BlockedDnsReason::EarlierLookups, {}},
             u"On, but a DNS server is blocked for two minutes: earlier lookups could still reach it"_s}};
        for (const auto &[blocked, expected] : texts) {
            QCOMPARE(splitDnsStateText({SplitDnsState::Active, {blocked}}, catalog), expected);
            QCOMPARE(splitDnsStateText({SplitDnsState::Changing, {blocked}}, catalog),
                     u"Changing"_s);
            QCOMPARE(splitDnsRowText(PolicyCondition::Ready, true,
                                     {SplitDnsState::Active, {blocked}}, catalog),
                     u"Needs attention"_s);
        }
    }

    void helpsWithTheFieldsOfSplitDns() {
        QCOMPARE(domainHelp(QString(), catalog), u"Includes subdomains, like nas.home.arpa."_s);
        QCOMPARE(domainHelp(u"Lan"_s, catalog), u"Includes subdomains, like nas.lan."_s);
        QCOMPARE(domainHelp(u"a b"_s, catalog), QString());
        QCOMPARE(splitDnsPathHelp(SplitDnsPath::Automatic, rule, catalog),
                 u"Use the local network at home and WireGuard when away."_s);
        QCOMPARE(splitDnsPathHelp(SplitDnsPath::Automatic, LocalRule(), catalog),
                 u"Use this rule wherever it applies, otherwise use WireGuard."_s);
        QCOMPARE(splitDnsPathHelp(SplitDnsPath::Tunnel, {}, catalog),
                 u"Use WireGuard for these domains, except where it is paused."_s);
        checkTexts<SplitDnsPath>([](auto path) { return splitDnsPathText(path, catalog); });
        QCOMPARE(localRuleNoteText(LocalRuleNote::None, catalog), QString());
        QCOMPARE(localRuleNoteText(LocalRuleNote::RuleOff, catalog), u"This local rule is off."_s);
    }

    void hasATextForEveryProblem() {
        // A range that is used twice is found by the app or by the service.
        checkTexts<EditorProblem>([](auto problem) { return problemText(problem, catalog); }, 1);
        QCOMPARE(problemText(MaybeProblem(), catalog), QString());
        checkTexts<DeleteTunnelError>(
            [](auto error) { return deleteTunnelErrorText(error, catalog); });
        // Only the last two share one.
        checkTexts<ImportProblem>(
            [](auto problem) { return importErrorText({.problem = problem}, catalog); }, 1);
        const auto mtu = [](SettingFault fault) {
            return importErrorText({ImportProblem::InvalidSetting, u"MTU"_s, fault}, catalog);
        };
        QCOMPARE(mtu(SettingFault::Wrong), u"MTU has a wrong value."_s);
        QCOMPARE(mtu(SettingFault::Missing), u"MTU is missing."_s);
        QCOMPARE(mtu(SettingFault::Twice), u"MTU is there twice."_s);
        using enum PolicyCondition;
        QCOMPARE(policyConditionText(Loading, catalog), QString());
        QCOMPARE(policyConditionText(Ready, catalog), QString());
        QCOMPARE(
            policyConditionText(Unreadable, catalog),
            u"This version of Krtek can’t read your saved WireGuard and local settings. They have "
            "not been changed. Update Krtek."_s);
        QCOMPARE(policyConditionText(SplitDnsInvalid, catalog), QString());
    }

    void saysWhatWasNotSavedAndWhy() {
        const auto saving = [](EditorProblem problem) { return problemText(problem, catalog); };
        const auto importing = [](ImportProblem problem) {
            return importSaveErrorText({.problem = problem}, catalog);
        };
        const QString notSaved = u"Not saved. The settings from before still apply."_s;
        const QString full =
            u"Not saved: the disk is full. The settings from before still apply."_s;
        const QString readOnly =
            u"Not saved: the disk can’t be written to. The settings from before still apply."_s;
        const QString twice = u"A routed range is already used by a local network rule."_s;
        const QString away = u"Krtek’s service does not answer. This may not be saved."_s;
        QCOMPARE(saving(EditorProblem::SaveFailed), notSaved);
        QCOMPARE(saving(EditorProblem::DiskFull), full);
        QCOMPARE(saving(EditorProblem::DiskNotWritable), readOnly);
        QCOMPARE(saving(EditorProblem::RangeUsedTwice), twice);
        QCOMPARE(saving(EditorProblem::ServiceAway), away);
        QCOMPARE(importing(ImportProblem::Unexpected), notSaved);
        QCOMPARE(importing(ImportProblem::InvalidInput), notSaved);
        QCOMPARE(importing(ImportProblem::DiskFull), full);
        QCOMPARE(importing(ImportProblem::DiskNotWritable), readOnly);
        QCOMPARE(importing(ImportProblem::RangeUsedTwice), twice);
        QCOMPARE(importing(ImportProblem::Unavailable), away);
        const auto deleting = [](DeleteTunnelError error) {
            return deleteTunnelErrorText(error, catalog);
        };
        QCOMPARE(deleting(DeleteTunnelError::Failed), u"The tunnel was not deleted."_s);
        QCOMPARE(deleting(DeleteTunnelError::DiskFull), u"Not deleted: the disk is full."_s);
        QCOMPARE(deleting(DeleteTunnelError::DiskNotWritable),
                 u"Not deleted: the disk can’t be written to."_s);
        QCOMPARE(deleting(DeleteTunnelError::ServiceAway),
                 u"Krtek’s service does not answer. The tunnel may not be deleted."_s);
    }

    void doesNotAdviseToTryAgainWhenTheImportIsGone() {
        const auto text = [](ImportProblem problem) {
            return importSaveErrorText({.problem = problem}, catalog);
        };
        const QString expired =
            u"This review expired. Cancel and import the configuration again."_s;
        QCOMPARE(text(ImportProblem::PreviewExpired), expired);
        QCOMPARE(text(ImportProblem::PolicyChanged), problemText(EditorProblem::Conflict, catalog));
        QCOMPARE(text(ImportProblem::Unsupported), u"This is not available in this version yet."_s);
    }

    void showsWhatWasImported() {
        QCOMPARE(endpointText(u"vpn.example.net"_s, 1), u"vpn.example.net:1"_s);
        QCOMPARE(endpointText(u"2001:db8::1"_s, 1), u"[2001:db8::1]:1"_s);
        QCOMPARE(endpointText(u"[2001:db8::1]"_s, 1), u"[2001:db8::1]:1"_s);
        QCOMPARE(protocolName(false), u"WireGuard"_s);
        QCOMPARE(protocolName(true), u"AmneziaWG"_s);
        QCOMPARE(valuesText({u"a"_s, u"b"_s}, catalog), u"a, b"_s);
        QCOMPARE(valuesText({}, catalog), u"None"_s);
        QCOMPARE(ignoredSettings({{u"Interface"_s, u"Table"_s, 0},
                                  {u"Interface"_s, u"PostUp"_s, 1},
                                  {u"Interface"_s, u"PostUp"_s, 2}}),
                 (QStringList{u"Table"_s, u"PostUp"_s}));
    }
};

QTEST_APPLESS_MAIN(NetworkTextsTest)
#include "tst_network-texts.moc"
