// SPDX-License-Identifier: GPL-3.0-or-later
// Carries over test/unit/private-networks/grpc-conversions.spec.ts. What the snapshot does is in
// tst_policy-store.cpp.
#include "network-conversions.h"

#include <QFile>
#include <QMetaEnum>
#include <QProtobufSerializer>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;
using namespace krtek::networks;

namespace {

const QString ruleId = u"00000000-0000-0000-0000-000000000001"_s;
const QString tunnelId = u"b0b28095-1f34-48e9-b432-7844a81d7ca5"_s;
const QString secretRef = u"1084667e-b00b-4dc6-918d-a30f7a8d647c"_s;
const QString burrow = u"427572726f77"_s;
const QString binaryName = u"ff00fe"_s; // bytes that are no text
const QByteArray publicKey(32, 9);

rpc::HomeConditionGroup groupOf(rpc::HomeConditionGroup::Network network, const QString &name,
                                const QString &range) {
    rpc::HomeConditionGroup group;
    group.setNetwork(network);
    if (!name.isNull())
        group.setSsidHex(name);
    if (!range.isNull())
        group.setCidr(range);
    return group;
}

rpc::HomeTunnel storedTunnel() {
    using Network = rpc::HomeConditionGroup::Network;
    rpc::HomeConditions conditions;
    conditions.setEnabled(true);
    conditions.setMode(rpc::HomeConditions::Mode::CONNECT_ONLY_ON_MATCH);
    // For older clients. What counts are the groups.
    conditions.setSsidHex({binaryName});
    conditions.setCidrs({u"0.0.0.0/0"_s});
    conditions.setGroups({groupOf(Network::WIFI, binaryName, u"192.168.1.0/24"_s),
                          groupOf(Network::ETHERNET, {}, {}), groupOf(Network::ANY_WIFI, {}, {}),
                          groupOf(Network::ANY, {}, u"10.0.0.0/8"_s)});
    rpc::HomeTunnel tunnel;
    tunnel.setId_proto(tunnelId);
    tunnel.setSecretRef(secretRef);
    tunnel.setEnabled(true);
    tunnel.setAddresses({u"10.0.0.2/24"_s});
    // Doubles are kept, since the comparison is exact.
    tunnel.setRoutedPrefixes({u"10.3.0.0/16"_s, u"10.3.0.0/16"_s});
    tunnel.setPeerAllowedIps({u"0.0.0.0/0"_s});
    tunnel.setPeerPublicKey(publicKey);
    tunnel.setEndpointHost(u"home.example"_s);
    tunnel.setEndpointPort(51820);
    tunnel.setPersistentKeepalive(0);
    tunnel.setDnsServers({u"10.0.0.1"_s});
    tunnel.setConditions(conditions);
    return tunnel;
}

rpc::LocalBypassRule storedRule() {
    rpc::LocalBypassRule rule;
    rule.setId_proto(ruleId);
    rule.setName(u"Home"_s);
    rule.setEnabled(true);
    rule.setCidrs({u"192.168.1.0/24"_s});
    rule.setSsidIds({QByteArray("\xff\0\xfe", 3)});
    return rule;
}

rpc::SplitDnsPolicy storedSplitDns() {
    rpc::TunnelDnsAssociation association;
    association.setProfileId(tunnelId);
    rpc::SplitDnsPolicy splitDns;
    splitDns.setEnabled(true);
    splitDns.setSuffixes({u".HOME."_s, u"home"_s, u"*.wrong"_s});
    splitDns.setHomeResolver(u"fd71:7274:656b:10::53"_s);
    splitDns.setLocalRuleId(ruleId);
    splitDns.setHomeTunnel(association);
    splitDns.setPathMode(rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_AUTOMATIC);
    return splitDns;
}

rpc::LocalNetworkAccess storedPolicy() {
    rpc::LocalNetworkAccess policy;
    policy.setEnabled(true);
    policy.setSkipLocalRulesForExcludedApps(false);
    policy.setRules({storedRule()});
    policy.setSplitDns(storedSplitDns());
    policy.setHomeTunnels({storedTunnel()});
    policy.setSupportsSplitDnsPathModes(true);
    return policy;
}

template <typename Message, typename Change> Message with(Message message, Change change) {
    change(message);
    return message;
}

Policy read(const rpc::LocalNetworkAccess &stored) {
    return readPolicy(stored, 1).value();
}

QByteArray write(const QProtobufMessage &message) {
    QProtobufSerializer serializer;
    return message.serialize(&serializer);
}

template <typename Message> Message parse(const QByteArray &data) {
    QProtobufSerializer serializer;
    Message message;
    if (!message.deserialize(&serializer, data))
        qFatal("Can't read the test data");
    return message;
}

CallError refusedWith(StatusCode code) {
    return {.code = code, .message = u"PrivateKey = canary"_s};
}

} // namespace

class NetworkConversionsTest : public QObject {
    Q_OBJECT

private slots:
    void readsEveryField() {
        const Policy expected{
            .snapshot = 5,
            .enabled = true,
            .rules = {{.id = ruleId,
                       .name = u"Home"_s,
                       .enabled = true,
                       .ranges = {u"192.168.1.0/24"_s},
                       .wifiNames = {binaryName}}},
            .skipLocalRulesForExcludedApps = false,
            .splitDns = {.enabled = true,
                         .suffixes = {u".HOME."_s, u"home"_s, u"*.wrong"_s},
                         .resolver = u"fd71:7274:656b:10::53"_s,
                         .localRuleId = ruleId,
                         .tunnel = SplitDns::Tunnel{tunnelId},
                         .path = SplitDnsPath::Automatic},
            .tunnels = {{.id = tunnelId,
                         // SHA-256 of the reference to the keys
                         .importId = u"6a62a1dfe0d9fea1e9bd90e9c9c7f1b0"_s,
                         .enabled = true,
                         .throughMullvad = false,
                         .routedRanges = {u"10.3.0.0/16"_s, u"10.3.0.0/16"_s},
                         .conditions = {.enabled = true,
                                        .mode = ConditionMode::ConnectOnlyOnMatch,
                                        .groups = {{.network = GroupNetwork::Wifi,
                                                    .wifiName = binaryName,
                                                    .range = u"192.168.1.0/24"_s},
                                                   {.network = GroupNetwork::Ethernet},
                                                   {.network = GroupNetwork::AnyWifi},
                                                   {.range = u"10.0.0.0/8"_s}}},
                         .allowedIps = {u"0.0.0.0/0"_s},
                         .addresses = {u"10.0.0.2/24"_s},
                         .endpointHost = u"home.example"_s,
                         .endpointPort = 51820,
                         .dnsServers = {u"10.0.0.1"_s},
                         .persistentKeepalive = 0,
                         .amneziaWg = false}},
            .supportsSplitDnsPaths = true,
        };
        auto policy = readPolicy(storedPolicy(), 5);
        QVERIFY(policy);
        QCOMPARE(policy->tunnels[0].importId.size(), 64);
        policy->tunnels[0].importId = expected.tunnels[0].importId;
        QCOMPARE(*policy, expected);
    }

    void readsMissingSettingsAsTheDefaults() {
        QCOMPARE(readPolicy({}, 1), Policy{.snapshot = 1});
        QVERIFY(Policy().skipLocalRulesForExcludedApps);
    }

    // Everything of a value type that text can come out of.
    void givesNoKeys() {
        const Tunnel tunnel = read(storedPolicy()).tunnels[0];
        const auto *meta = &Tunnel::staticMetaObject;
        for (int i = 0; i < meta->propertyCount(); ++i) {
            const QVariant value = meta->property(i).readOnGadget(&tunnel);
            QVERIFY(value.canConvert<QString>() || value.canConvert<QStringList>() ||
                    value.metaType() == QMetaType::fromType<Conditions>());
            const QString text = value.toString() + value.toStringList().join(u' ');
            QVERIFY2(!text.contains(QString::fromLatin1(publicKey.toBase64())),
                     meta->property(i).name());
            QVERIFY2(!text.contains(secretRef), meta->property(i).name());
        }
    }

    void tellsAnotherImportFromAChange() {
        const auto importId = [](auto change) {
            auto policy = storedPolicy();
            policy.setHomeTunnels({with(storedTunnel(), change)});
            return read(policy).tunnels[0].importId;
        };
        const QString first = importId([](auto &) {});
        QCOMPARE(importId([](auto &tunnel) { tunnel.setEnabled(false); }), first);
        QCOMPARE(importId([](auto &tunnel) { tunnel.setRoutedPrefixes({}); }), first);
        // The service keeps the id of the tunnel, and the server can be the same one.
        QCOMPARE_NE(importId([](auto &tunnel) { tunnel.setSecretRef(ruleId); }), first);
    }

    void doesNotShowWhatItDoesNotUnderstandAsOff_data() {
        QTest::addColumn<rpc::LocalNetworkAccess>("stored");
        const auto rule = [](const char *name, auto change) {
            auto policy = storedPolicy();
            policy.setRules({with(storedRule(), change)});
            QTest::newRow(name) << policy;
        };
        const auto splitDns = [](const char *name, auto change) {
            auto policy = storedPolicy();
            policy.setSplitDns(with(storedSplitDns(), change));
            QTest::newRow(name) << policy;
        };
        const auto tunnel = [](const char *name, auto change) {
            auto policy = storedPolicy();
            policy.setHomeTunnels({with(storedTunnel(), change)});
            QTest::newRow(name) << policy;
        };
        const auto conditions = [&tunnel](const char *name, auto change) {
            tunnel(name, [change](auto &t) { t.setConditions(with(t.conditions(), change)); });
        };
        rule("public range", [](auto &r) { r.setCidrs({u"8.8.8.0/24"_s}); });
        rule("id of a rule", [](auto &r) { r.setId_proto(u"1-1-1-1-1"_s); });
        rule("long Wi-Fi name", [](auto &r) { r.setSsidIds({QByteArray(33, 'a')}); });
        splitDns("name as resolver", [](auto &s) { s.setHomeResolver(u"router.home"_s); });
        splitDns("empty resolver", [](auto &s) { s.setHomeResolver(QString()); });
        splitDns("id of its rule", [](auto &s) { s.setLocalRuleId(u"home"_s); });
        splitDns("path", [](auto &s) { s.setPathMode(rpc::SplitDnsPathMode(99)); });
        tunnel("short key", [](auto &t) { t.setPeerPublicKey(QByteArray(31, 9)); });
        tunnel("routed range", [](auto &t) { t.setRoutedPrefixes({u"home"_s}); });
        tunnel("DNS server", [](auto &t) { t.setDnsServers({u"home"_s}); });
        tunnel("port", [](auto &t) { t.setEndpointPort(65536); });
        tunnel("MTU", [](auto &t) { t.setMtu(65536); });
        tunnel("reference to the keys", [](auto &t) { t.setSecretRef(QString()); });
        using Network = rpc::HomeConditionGroup::Network;
        const auto group = [&conditions](const char *name, const rpc::HomeConditionGroup &group) {
            conditions(name, [group](auto &c) { c.setGroups({group}); });
        };
        group("Wi-Fi name", groupOf(Network::WIFI, u"xyz"_s, {}));
        group("range of IPv6", groupOf(Network::ANY, {}, u"fd00::/8"_s));
        group("network of a group", groupOf(Network(9), {}, u"10.0.0.0/8"_s));
        conditions("mode", [](auto &c) { c.setMode(rpc::HomeConditions::Mode(9)); });
    }

    void doesNotShowWhatItDoesNotUnderstandAsOff() {
        QFETCH(rpc::LocalNetworkAccess, stored);
        QVERIFY(!readPolicy(stored, 1));
    }

    void keepsWhatTheAppCanNotSee() {
        const auto stored = storedPolicy();
        Policy policy = read(stored);
        policy.tunnels[0].enabled = false;
        policy.tunnels[0].routedRanges = {u"10.4.0.0/16"_s};
        policy.tunnels[0].endpointHost = u"other"_s;
        const auto saved = writePolicy(stored, policy).value().homeTunnels().first();
        QCOMPARE(saved.enabled(), false);
        QCOMPARE(saved.routedPrefixes(), QStringList{u"10.4.0.0/16"_s});
        QCOMPARE(saved.peerPublicKey(), publicKey);
        QCOMPARE(saved.secretRef(), secretRef);
        QCOMPARE(saved.endpointHost(), u"home.example"_s);
        // The change is compared with the stored settings themselves.
        QCOMPARE(stored, storedPolicy());
    }

    void writesBackEverythingItRead() {
        const auto stored = storedPolicy();
        auto saved = writePolicy(stored, read(stored)).value();
        QCOMPARE(saved.supportsSplitDnsPathModes(), false); // only the service says so
        saved.setSupportsSplitDnsPathModes(true);
        QCOMPARE(saved, stored);
        QCOMPARE(write(saved), write(stored));

        const rpc::LocalNetworkAccess nothing;
        QVERIFY(!writePolicy(nothing, read(nothing)).value().hasSplitDns());
    }

    // What a newer service has added, at every level that a change passes through.
    void keepsUnknownFields() {
        const QByteArray unknown = QByteArray::fromHex("b20603") + "new"; // field 102
        const auto extended = [&unknown]<typename Message>(const Message &message) {
            return parse<Message>(write(message) + unknown);
        };
        auto association = extended(storedSplitDns().homeTunnel());
        auto splitDns = extended(storedSplitDns());
        splitDns.setHomeTunnel(association);
        auto tunnel = extended(storedTunnel());
        auto conditions = storedTunnel().conditions();
        auto groups = conditions.groups();
        groups[0] = extended(groups[0]);
        conditions.setGroups(groups);
        tunnel.setConditions(extended(conditions));
        auto stored = extended(storedPolicy());
        stored.setRules({extended(storedRule())});
        stored.setSplitDns(splitDns);
        stored.setHomeTunnels({tunnel});
        QCOMPARE(write(stored).count(unknown), 7);

        Policy policy = read(stored);
        policy.enabled = false;
        policy.rules[0].name = u"Other"_s;
        policy.rules << LocalRule{.id = tunnelId};
        policy.splitDns.path = SplitDnsPath::Local;
        policy.tunnels[0].conditions.enabled = false;
        const auto saved = writePolicy(stored, policy).value();
        QCOMPARE(write(saved).count(unknown), 7);
        QCOMPARE(saved.rules()[0].name(), u"Other"_s);
        QCOMPARE(saved.rules()[1].id_proto(), tunnelId);

        // What the user deletes is gone with all of it.
        policy.rules.clear();
        policy.splitDns.tunnel.reset();
        QCOMPARE(write(writePolicy(stored, policy).value()).count(unknown), 5);
    }

    // Without groups, what is there for older clients would bring them back.
    void removesTheLastGroupForOlderClientsToo() {
        Policy policy = read(storedPolicy());
        const auto save = [&policy] {
            return writePolicy(storedPolicy(), policy).value().homeTunnels().first().conditions();
        };
        policy.tunnels[0].conditions.groups.resize(1);
        QCOMPARE(save().groups().size(), 1);
        QCOMPARE(save().ssidHex(), QStringList{binaryName});
        policy.tunnels[0].conditions = {};
        QVERIFY(save().groups().isEmpty() && save().ssidHex().isEmpty());
        QVERIFY(save().cidrs().isEmpty());
    }

    // It only sends names and ranges, and only reads those.
    void keepsTheConditionsOfAServiceWithoutGroups() {
        rpc::HomeConditions old;
        old.setEnabled(true);
        old.setSsidHex({burrow, binaryName});
        old.setCidrs({u"10.0.0.0/8"_s});
        const auto policyWith = [](const rpc::HomeConditions &conditions) {
            return with(storedPolicy(), [&](auto &policy) {
                policy.setHomeTunnels(
                    {with(storedTunnel(), [&](auto &t) { t.setConditions(conditions); })});
            });
        };
        const auto stored = policyWith(old);
        const Policy policy = read(stored);
        const ConditionGroup first{.network = GroupNetwork::Wifi, .wifiName = burrow};
        const ConditionGroup second{.network = GroupNetwork::Wifi, .wifiName = binaryName};
        const ConditionGroup range{.range = u"10.0.0.0/8"_s};
        const ConditionGroup wired{.network = GroupNetwork::Ethernet};
        QCOMPARE(policy.tunnels[0].conditions.groups, (QList{first, second, range}));

        const auto save = [](const rpc::LocalNetworkAccess &stored, Policy policy,
                             const QList<ConditionGroup> &groups) {
            policy.tunnels[0].conditions.groups = groups;
            return writePolicy(stored, policy);
        };
        const auto seenByIt = [](const auto &saved) {
            const auto conditions = saved.value().homeTunnels().first().conditions();
            return std::pair(conditions.ssidHex(), conditions.cidrs());
        };
        using Seen = std::pair<QStringList, QStringList>;
        // Something else is saved.
        Policy other = policy;
        other.enabled = !other.enabled;
        QCOMPARE(seenByIt(writePolicy(stored, other)), Seen(old.ssidHex(), old.cidrs()));
        QCOMPARE(seenByIt(save(stored, policy, {second})), Seen({binaryName}, {}));
        QCOMPARE(seenByIt(save(stored, policy, {})), Seen());
        // It would lose these, and nobody would notice.
        for (const ConditionGroup &group :
             {wired, ConditionGroup{.network = GroupNetwork::AnyWifi},
              ConditionGroup{
                  .network = GroupNetwork::Wifi, .wifiName = burrow, .range = range.range}})
            QCOMPARE(save(stored, policy, {first, group}).error(), PolicyError::Unsupported);

        // Without conditions it looks like any other service.
        const auto empty = policyWith({});
        const auto added = save(empty, read(empty), {first, range});
        QCOMPARE(seenByIt(added), Seen({burrow}, {range.range}));
        QCOMPARE(added.value().homeTunnels().first().conditions().groups().size(), 2);
        const auto notForIt = save(empty, read(empty), {first, wired});
        QCOMPARE(seenByIt(notForIt), Seen());
        QCOMPARE(notForIt.value().homeTunnels().first().conditions().groups().size(), 2);
    }

    void turnsOffWhatIsNoLongerSet() {
        Policy policy = read(storedPolicy());
        policy.splitDns = {};
        const auto splitDns = writePolicy(storedPolicy(), policy).value().splitDns();
        QCOMPARE(splitDns, rpc::SplitDnsPolicy());
    }

    void refusesATunnelThatIsNotStored() {
        Policy policy = read(storedPolicy());
        policy.tunnels[0].id = ruleId;
        QCOMPARE(writePolicy(storedPolicy(), policy).error(), PolicyError::Conflict);
    }

    void keepsAmneziaWithoutShowingIt() {
        rpc::HomeAmnezia amnezia;
        amnezia.setParameters(u"Jc = 4"_s);
        amnezia.setHeaderProtection(true);
        rpc::LocalNetworkAccess stored;
        stored.setHomeTunnels({with(storedTunnel(), [&](auto &t) { t.setAmnezia(amnezia); })});
        Policy policy = read(stored);
        QVERIFY(policy.tunnels[0].amneziaWg);
        policy.tunnels[0].enabled = false;
        const auto saved = writePolicy(stored, policy).value().homeTunnels().first();
        QCOMPARE(saved.enabled(), false);
        QCOMPARE(saved.amnezia(), amnezia);
    }

    void readsEveryStateOfTheTunnel() {
        const auto phase = [](auto change) {
            return readTunnelStatus(with(statusOf(1), change)).value().phase;
        };
        using Error = rpc::HomeTunnelStatus::Error;
        QCOMPARE(phase([](auto &s) { s.setInactive({}); }), TunnelPhase::Inactive);
        QCOMPARE(phase([](auto &s) { s.setConnecting({}); }), TunnelPhase::Connecting);
        QCOMPARE(phase([](auto &s) { s.setWaitingForNetwork({}); }),
                 TunnelPhase::WaitingForNetwork);
        QCOMPARE(phase([](auto &s) { s.setError(Error::CREDENTIALS_UNAVAILABLE); }),
                 TunnelPhase::KeysUnavailable);
        QCOMPARE(phase([](auto &s) { s.setError(Error::CARRIER_FAILED); }), TunnelPhase::Failed);
        QCOMPARE(phase([](auto &s) { s.setError(Error::WAITING_FOR_MULLVAD); }),
                 TunnelPhase::WaitingForMullvad);
        const auto connected = readTunnelStatus(
            with(statusOf(1), [](auto &s) { s.setLastHandshakeUnixSeconds(123); }));
        QCOMPARE(connected->phase, TunnelPhase::Connected);
        QCOMPARE(connected->lastHandshake, 123);
    }

    void readsWhatKeepsTheTunnelFromConnecting() {
        const auto problem = [](int number) {
            return readTunnelStatus(with(statusOf(1),
                                         [number](auto &s) {
                                             s.setConnecting({});
                                             s.setProblem(rpc::HomeTunnelStatus::Problem(number));
                                         }))
                .value()
                .problem;
        };
        for (int number = 0; number <= int(TunnelProblem::MullvadNotConnected); ++number)
            QCOMPARE(problem(number), TunnelProblem(number));
        // One that only a newer service knows is none.
        QCOMPARE(problem(99), TunnelProblem::None);
    }

    void readsWhyDnsServersAreBlocked() {
        using Reason = rpc::BlockedDnsServer::Reason;
        rpc::ConnectedWifi wifi;
        wifi.setUnknown(rpc::ConnectedWifi::UnknownReason::NOT_ON_WIFI);
        rpc::LocalNetworkStatus status;
        status.setRevision(3);
        status.setCurrentWifi(wifi);
        const auto server = [](Reason reason, const QString &domain) {
            rpc::BlockedDnsServer server;
            server.setAddress(u"192.0.2.53:53"_s);
            server.setReason(reason);
            server.setDomain(domain);
            return server;
        };
        status.setBlockedDns({server(Reason::SAME_DOMAIN, u"lab.home"_s),
                              server(Reason::ONE_LABEL, u"nas"_s),
                              server(Reason::EARLIER_LOOKUPS, {})});
        QCOMPARE(readLocalStatus(status).blockedDns,
                 (QList<BlockedDns>{{BlockedDnsReason::SameDomain, u"lab.home"_s},
                                    {BlockedDnsReason::OneLabel, u"nas"_s},
                                    {BlockedDnsReason::EarlierLookups, {}}}));
        status.setBlockedDns({server(Reason(99), {})});
        QCOMPARE(readLocalStatus(status), LocalStatus{.revision = 3});
    }

    void readsWhoIsAskedForTheNamesOfSplitDns() {
        using Way = rpc::SplitDnsAnswers::Way;
        rpc::ConnectedWifi wifi;
        wifi.setUnknown(rpc::ConnectedWifi::UnknownReason::NOT_ON_WIFI);
        rpc::LocalNetworkStatus status;
        status.setRevision(3);
        status.setCurrentWifi(wifi);
        QVERIFY(!readLocalStatus(status).splitDnsAnswers);
        const auto read = [&status](Way way) {
            rpc::SplitDnsAnswers answers;
            answers.setWay(way);
            answers.setServers({u"10.4.10.53"_s, u"10.4.10.54"_s});
            status.setSplitDnsAnswers(answers);
            return readLocalStatus(status).splitDnsAnswers;
        };
        for (const auto &[way, expected] : QList<std::pair<Way, SplitDnsWay>>{
                 {Way::NOBODY, SplitDnsWay::Nobody},
                 {Way::WIREGUARD, SplitDnsWay::WireGuard},
                 {Way::THIS_NETWORK, SplitDnsWay::ThisNetwork},
                 {Way::LOCAL_RULE, SplitDnsWay::LocalRule},
                 {Way::LIKE_OTHER_NAMES, SplitDnsWay::LikeOtherNames}})
            QCOMPARE(read(way), (SplitDnsAnswers{expected, {u"10.4.10.53"_s, u"10.4.10.54"_s}}));
        // The rest still counts.
        QVERIFY(!read(Way(99)));
        QCOMPARE(readLocalStatus(status).revision, 3);
        QCOMPARE(readLocalStatus(status).connectedWifi, ConnectedWifi(WifiUnknown::NotOnWifi));
    }

    void readsThatNothingIsBlocked() {
        using Problem = rpc::LocalNetworkStatus::MullvadTableProblem;
        rpc::ConnectedWifi wifi;
        wifi.setUnknown(rpc::ConnectedWifi::UnknownReason::NOT_ON_WIFI);
        rpc::LocalNetworkStatus status;
        status.setRevision(3);
        status.setCurrentWifi(wifi);
        QVERIFY(!readLocalStatus(status).mullvadTable);
        QVERIFY(!readLocalStatus(status).rangesDirect);
        status.setRangesDirect(true);
        QVERIFY(readLocalStatus(status).rangesDirect);
        status.setMullvadTable(Problem::MULLVAD_TABLE_PROBLEM_REFUSED);
        QCOMPARE(readLocalStatus(status).mullvadTable, MullvadTableProblem::Refused);
        status.setMullvadTable(Problem::MULLVAD_TABLE_PROBLEM_OWNED_BY_ANOTHER);
        QCOMPARE(readLocalStatus(status).mullvadTable, MullvadTableProblem::OwnedByAnother);
        // Another reason is no less serious, and it counts even if the rest can't be read.
        status.setMullvadTable(Problem(99));
        status.setForwarding(rpc::LocalNetworkStatus::ForwardingAvailability(99));
        QCOMPARE(readLocalStatus(status),
                 (LocalStatus{.revision = 3, .mullvadTable = MullvadTableProblem::Refused}));
    }

    void readsWhyTheTunnelIsPausedAndWhere() {
        const auto paused = [](auto change) {
            rpc::HomeConditionPause pause;
            change(pause);
            return readTunnelStatus(
                with(statusOf(1), [&](auto &s) { s.setPausedByCondition(pause); }));
        };
        const auto byRange = paused([](auto &p) { p.setMatchingCidr(u"10.4.200.0/26"_s); });
        QCOMPARE(byRange->phase, TunnelPhase::Paused);
        QCOMPARE(byRange->pauseReason, PauseReason::Group);
        QCOMPARE(byRange->pauseGroup, ConditionGroup{.range = u"10.4.200.0/26"_s});
        const auto byWifi = paused([](auto &p) { p.setMatchingSsidHex(burrow); });
        QCOMPARE(byWifi->pauseReason, PauseReason::Group);
        const ConditionGroup named{.network = GroupNetwork::Wifi, .wifiName = burrow};
        QCOMPARE(byWifi->pauseGroup, named);
        const auto wired = groupOf(rpc::HomeConditionGroup::Network::ETHERNET, {}, u"10.0.0.0/8"_s);
        const auto byGroup = paused([&wired](auto &p) { p.setMatchingGroup(wired); });
        QCOMPARE(byGroup->pauseReason, PauseReason::Group);
        QCOMPARE(byGroup->pauseGroup,
                 (ConditionGroup{.network = GroupNetwork::Ethernet, .range = u"10.0.0.0/8"_s}));
        QCOMPARE(paused([](auto &p) { p.setNoMatch({}); })->pauseReason, PauseReason::NoMatch);
        QCOMPARE(paused([](auto &p) { p.setUnknown({}); })->pauseReason, PauseReason::Unknown);
        QVERIFY(!paused([](auto &) {}));
        QVERIFY(!paused([](auto &p) { p.setMatchingCidr(u"10.4.200.1/26"_s); }));

        rpc::HomeConditionNetwork network;
        network.setTransport(rpc::HomeConditionNetwork::Transport::WIFI);
        network.setSsidHex(burrow);
        network.setAddresses({u"10.4.200.42/26"_s});
        auto status = statusOf(1);
        status.setInactive({});
        status.setNetwork(network);
        QCOMPARE(readTunnelStatus(status)->network,
                 (CurrentNetwork{.transport = Transport::Wifi,
                                 .wifiName = burrow,
                                 .addresses = {u"10.4.200.42/26"_s}}));
        network.setSsidHex(u"xyz"_s);
        status.setNetwork(network);
        QVERIFY(!readTunnelStatus(status));
    }

    void ignoresAStatusThatSaysNothingUsable() {
        const auto handshake = [](qint64 seconds) {
            return [seconds](auto &s) { s.setLastHandshakeUnixSeconds(seconds); };
        };
        QVERIFY(!readTunnelStatus(statusOf(1)));
        QVERIFY(!readTunnelStatus(with(statusOf(0), handshake(123))));
        for (const qint64 seconds : {qint64(0), qint64(-1), std::numeric_limits<qint64>::max()})
            QVERIFY(!readTunnelStatus(with(statusOf(1), handshake(seconds))));
        QVERIFY(!readTunnelStatus(with(
            statusOf(1), [](auto &s) { s.setError(rpc::HomeTunnelStatus::Error::UNSPECIFIED); })));
    }

    // The messages that the service and Android are tested with.
    void readsTheSharedLocalStatuses() {
        QFile file(QStringLiteral(SHARED_TESTDATA "/local-network-status.hex"));
        QVERIFY(file.open(QIODevice::ReadOnly));
        QList<ConnectedWifi> wifis;
        for (const QByteArray &line : file.readAll().split('\n')) {
            if (line.trimmed().isEmpty())
                continue;
            const auto status =
                readLocalStatus(parse<rpc::LocalNetworkStatus>(QByteArray::fromHex(line)));
            wifis << status.connectedWifi;
            QVERIFY(status.observerAvailable);
            QCOMPARE(status.forwarding, Forwarding::NotAvailable);
            QCOMPARE(status.rules.size(), 13);
            QCOMPARE(status.rules[0].phase, RulePhase::ConditionsMet);
            for (int i = 1; i < 13; ++i) {
                QCOMPARE(status.rules[i].phase, RulePhase::Inactive);
                QCOMPARE(status.rules[i].reason, RuleInactive(i - 1));
            }
        }
        QCOMPARE(wifis, (QList<ConnectedWifi>{u"00ff4120"_s, WifiUnknown::PermissionMissing,
                                              WifiUnknown::LocationOff, WifiUnknown::NotOnWifi,
                                              WifiUnknown::MultipleWifi, WifiUnknown::Pending}));
    }

    void readsWhatHoldsTheRanges() {
        using From = rpc::LocalNetworkStatus;
        rpc::ConnectedWifi wifi;
        wifi.setUnknown(rpc::ConnectedWifi::UnknownReason::NOT_ON_WIFI);
        From status;
        status.setCurrentWifi(wifi);
        const auto isRead = [&status](std::optional<Unprotected> unprotected,
                                      SplitDnsState splitDns, LocalGuard guard) {
            const auto read = readLocalStatus(parse<From>(write(status)));
            return read.unprotected == unprotected && read.splitDns == splitDns &&
                   read.localGuard == guard;
        };
        QVERIFY(isRead({}, SplitDnsState::NotReported, LocalGuard::NotReported));
        status.setUnprotected(From::UnprotectedReason::INTERRUPTED);
        status.setSplitDns(From::SplitDnsState::SPLIT_DNS_PORT_IN_USE);
        status.setLocalGuard(From::LocalGuard::LOCAL_GUARD_SEVERAL_CABLES);
        QVERIFY(
            isRead(Unprotected::Interrupted, SplitDnsState::PortInUse, LocalGuard::SeveralCables));
        status.setUnprotected(From::UnprotectedReason::VPN_PERMISSION_MISSING);
        status.setSplitDns(From::SplitDnsState::SPLIT_DNS_FAILED);
        status.setLocalGuard(From::LocalGuard::LOCAL_GUARD_CLOSED);
        QVERIFY(
            isRead(Unprotected::VpnPermissionMissing, SplitDnsState::Failed, LocalGuard::Closed));
        status.setUnprotected(From::UnprotectedReason(99));
        status.setSplitDns(From::SplitDnsState(99));
        status.setLocalGuard(From::LocalGuard(99));
        QVERIFY(
            isRead(Unprotected::Interrupted, SplitDnsState::NotReported, LocalGuard::NotReported));
    }

    void keepsTheRevisionOfAStatusItDoesNotUnderstand() {
        rpc::LocalNetworkStatus status;
        status.setRevision(7);
        status.setObserverAvailable(true);
        QCOMPARE(readLocalStatus(status), LocalStatus{.revision = 7});
        // What is not blocked is still told, together with anything that only a newer service knows.
        status.setUnprotected(rpc::LocalNetworkStatus::UnprotectedReason::INTERRUPTED);
        QCOMPARE(readLocalStatus(status),
                 (LocalStatus{.revision = 7, .unprotected = Unprotected::Interrupted}));
        QCOMPARE(LocalStatus().connectedWifi, ConnectedWifi(WifiUnknown::Pending));
    }

    void sendsEveryFieldOfTheForm() {
        const auto manual = writeManualImport({.privateKey = u"private"_s,
                                               .addresses = u"addresses"_s,
                                               .dns = u"dns"_s,
                                               .mtu = u"mtu"_s,
                                               .publicKey = u"public"_s,
                                               .presharedKey = u"preshared"_s,
                                               .allowedIps = u"allowed"_s,
                                               .endpoint = u"endpoint"_s,
                                               .keepalive = u"keepalive"_s})
                                .manual();
        QCOMPARE(manual.privateKey(), u"private"_s);
        QCOMPARE(manual.addresses(), u"addresses"_s);
        QCOMPARE(manual.dns(), u"dns"_s);
        QCOMPARE(manual.mtu(), u"mtu"_s);
        QCOMPARE(manual.publicKey(), u"public"_s);
        QCOMPARE(manual.presharedKey(), u"preshared"_s);
        QCOMPARE(manual.allowedIps(), u"allowed"_s);
        QCOMPARE(manual.endpoint(), u"endpoint"_s);
        QCOMPARE(manual.keepalive(), u"keepalive"_s);
        QCOMPARE(writeImportText("[Interface]").configuration().utf8(), "[Interface]");
    }

    void tellsUnchangedRangesFromNone() {
        const auto unchanged = writeConfirmation({.draftId = u"draft"_s});
        QCOMPARE(unchanged.draft().id_proto(), u"draft"_s);
        QVERIFY(!unchanged.hasRoutes());
        QVERIFY(!unchanged.hasSplitDns());
        QVERIFY(
            writeConfirmation({.draftId = u"draft"_s, .routedRanges = QStringList()}).hasRoutes());
    }

    void leavesTheIdOfTheNewTunnelToTheService() {
        const auto confirmation =
            writeConfirmation({.draftId = u"draft"_s,
                               .splitDns = SplitDns{.enabled = true,
                                                    .suffixes = {u"home."_s},
                                                    .tunnel = SplitDns::Tunnel{},
                                                    .path = SplitDnsPath::Tunnel}});
        QVERIFY(confirmation.splitDns().hasHomeTunnel());
        QVERIFY(!confirmation.splitDns().homeTunnel().hasProfileId());
    }

    void readsAPreview() {
        rpc::HomeImportDraft draft;
        draft.setId_proto(u"draft"_s);
        rpc::HomeImportPreview preview;
        preview.setDraft(draft);
        preview.setEndpointHost(u"vpn.example.net"_s);
        preview.setMtu(1380);
        rpc::HomeImportPreview::IgnoredDirective ignored;
        ignored.setSection(u"Interface"_s);
        ignored.setKey(u"Table"_s);
        ignored.setLine(3);
        preview.setIgnored({ignored});
        rpc::HomeImportResult result;
        result.setDraft(preview);
        const auto read = readImportResult(result);
        QVERIFY(read);
        QCOMPARE(read.value().draftId, u"draft"_s);
        QCOMPARE(read.value().endpointHost, u"vpn.example.net"_s);
        QCOMPARE(read.value().mtu, 1380u);
        QVERIFY(!read.value().persistentKeepalive);
        QVERIFY(!read.value().amneziaWg);
        QCOMPARE(read.value().ignored, (QList<IgnoredSetting>{{u"Interface"_s, u"Table"_s, 3}}));
        QCOMPARE(readImportResult({}).error().problem, ImportProblem::Unexpected);
    }

    void hasAProblemOfItsOwnForEveryReason() {
        using Reason = rpc::HomeImportRefusal::Reason;
        const auto refuse = [](Reason reason, const QString &field) {
            rpc::HomeImportRefusal refusal;
            refusal.setReason(reason);
            refusal.setField(field);
            rpc::HomeImportResult result;
            result.setRefusal(refusal);
            return readImportResult(result).error();
        };
        const auto reasons = QMetaEnum::fromType<Reason>();
        QCOMPARE(reasons.keyCount(), 10);
        QSet<ImportProblem> problems;
        for (int i = 0; i < reasons.keyCount(); ++i)
            problems << refuse(Reason(reasons.value(i)), u"Jmin/Jmax"_s).problem;
        QCOMPARE(problems.size(), 10);
        QCOMPARE(refuse(Reason::INVALID_FIELD, u"Jmin/Jmax"_s),
                 (ImportError{ImportProblem::InvalidSetting, u"Jmin/Jmax"_s}));
        const auto fault = [](int number) {
            rpc::HomeImportRefusal refusal;
            refusal.setReason(Reason::INVALID_FIELD);
            refusal.setField(u"MTU"_s);
            refusal.setFault(rpc::HomeImportRefusal::Fault(number));
            rpc::HomeImportResult result;
            result.setRefusal(refusal);
            return readImportResult(result).error().fault;
        };
        QCOMPARE(fault(0), SettingFault::Wrong);
        QCOMPARE(fault(1), SettingFault::Missing);
        QCOMPARE(fault(2), SettingFault::Twice);
        QCOMPARE(fault(99), SettingFault::Wrong);
        // No promise of a name or a reason that isn't there.
        QCOMPARE(refuse(Reason::INVALID_FIELD, {}).problem, ImportProblem::InvalidInput);
        QCOMPARE(refuse(Reason(99), {}).problem, ImportProblem::InvalidInput);
    }

    void readsARoute() {
        rpc::ToolRouteInfo route;
        route.setKind(rpc::ToolRouteInfo::Kind::WIREGUARD_TUNNEL);
        route.setRange(u"10.4.200.0/24"_s);
        route.setCaptureEpoch(77);
        route.setNetworkHandle(89);
        QCOMPARE(readRoute(route), (Route{.kind = RouteKind::WireGuard,
                                          .range = u"10.4.200.0/24"_s,
                                          .captureEpoch = 77,
                                          .networkHandle = 89}));
        QCOMPARE(readRoute({}).kind, RouteKind::Unknown);
        route.setKind(rpc::ToolRouteInfo::Kind(99));
        QCOMPARE(readRoute(route).kind, RouteKind::Unknown);
    }

    void keepsTheNameOfEveryReasonToBlock() {
        using From = rpc::ToolRouteInfo::BlockReason;
        const auto from = QMetaEnum::fromType<From>();
        const auto to = QMetaEnum::fromType<BlockReason>();
        QCOMPARE(from.keyCount(), to.keyCount());
        for (int i = 0; i < from.keyCount(); ++i) {
            rpc::ToolRouteInfo route;
            route.setBlockReason(From(from.value(i)));
            QString expected = QString::fromLatin1(from.key(i));
            expected.remove("BLOCK_REASON_"_L1).remove(u'_');
            const char *name = to.valueToKey(int(readRoute(route).blockReason));
            QCOMPARE(QString::fromLatin1(name).toUpper(), expected);
        }
    }

    void neverNamesAServerThatWasNotAsked() {
        rpc::ToolRouteInfo route;
        route.setKind(rpc::ToolRouteInfo::Kind::BLOCKED);
        route.setBlockReason(rpc::ToolRouteInfo::BlockReason::SPLIT_DNS_UNAVAILABLE);
        rpc::DnsCheckAnswer answer;
        answer.setOutcome(rpc::DnsCheckAnswer::Outcome::BLOCKED);
        answer.setResponseCode(2);
        answer.setServer(u"10.4.200.53"_s);
        answer.setRoute(route);
        rpc::DnsCheckResponse response;
        response.setAnswers({answer});
        QCOMPARE(readDnsAnswers(response),
                 (QList<DnsAnswer>{{.outcome = DnsOutcome::Blocked,
                                    .responseCode = 2,
                                    .route = {.kind = RouteKind::Blocked,
                                              .blockReason = BlockReason::SplitDnsUnavailable}}}));
        answer.setOutcome(rpc::DnsCheckAnswer::Outcome::TIMEOUT);
        response.setAnswers({answer});
        QCOMPARE(readDnsAnswers(response)[0].server, u"10.4.200.53"_s);
    }

    // The word beside the code is worth more than the code.
    void readsWhyNothingWasSaved() {
        const QList<std::tuple<QByteArray, PolicyError, DeleteTunnelError, ImportProblem>> words{
            {"not_saved_disk_full"_ba, PolicyError::DiskFull, DeleteTunnelError::DiskFull,
             ImportProblem::DiskFull},
            {"not_saved_disk_not_writable"_ba, PolicyError::DiskNotWritable,
             DeleteTunnelError::DiskNotWritable, ImportProblem::DiskNotWritable},
            {"range_used_twice"_ba, PolicyError::RangeUsedTwice, DeleteTunnelError::RangeUsedTwice,
             ImportProblem::RangeUsedTwice},
            {"something_newer"_ba, PolicyError::Failed, DeleteTunnelError::Failed,
             ImportProblem::Unexpected}};
        for (const auto &[details, saving, deleting, importing] : words) {
            const CallError error{.code = StatusCode::Internal, .details = details};
            QCOMPARE(policyError(error), saving);
            QCOMPARE(deleteTunnelError(error), deleting);
            QCOMPARE(importError(error).problem, importing);
        }
        const CallError refused{.code = StatusCode::InvalidArgument,
                                .details = "range_used_twice"_ba};
        QCOMPARE(policyError(refused), PolicyError::RangeUsedTwice);
    }

    void namesWhatWentWrongWithoutTheMessage() {
        using enum StatusCode;
        QCOMPARE(policyError(refusedWith(Aborted)), PolicyError::Conflict);
        QCOMPARE(policyError(refusedWith(InvalidArgument)), PolicyError::Invalid);
        QCOMPARE(policyError(refusedWith(Internal)), PolicyError::Failed);
        QCOMPARE(policyError(refusedWith(Unimplemented)), PolicyError::Unsupported);
        QCOMPARE(deleteTunnelError(refusedWith(Aborted)), DeleteTunnelError::Conflict);
        QCOMPARE(deleteTunnelError(refusedWith(FailedPrecondition)),
                 DeleteTunnelError::InUseBySplitDns);
        QCOMPARE(deleteTunnelError(refusedWith(Unavailable)), DeleteTunnelError::Failed);
        QCOMPARE(deleteTunnelError(refusedWith(Unimplemented)), DeleteTunnelError::Unsupported);
        const auto problem = [](StatusCode code) { return importError(refusedWith(code)).problem; };
        QCOMPARE(problem(InvalidArgument), ImportProblem::InvalidInput);
        QCOMPARE(problem(FailedPrecondition), ImportProblem::PreviewExpired);
        QCOMPARE(problem(Aborted), ImportProblem::PolicyChanged);
        QCOMPARE(problem(Unavailable), ImportProblem::Unavailable);
        QCOMPARE(problem(DeadlineExceeded), ImportProblem::Unavailable);
        QCOMPARE(problem(Unimplemented), ImportProblem::Unsupported);
        QCOMPARE(problem(NoConnection), ImportProblem::Unavailable);
        QCOMPARE(problem(Internal), ImportProblem::Unexpected);
        QCOMPARE(importError(refusedWith(InvalidArgument)).setting, QString());
        QCOMPARE(toolError(refusedWith(Unavailable)), ToolError::Failed);
        QCOMPARE(toolError(refusedWith(Unimplemented)), ToolError::Unsupported);
        QCOMPARE(supportFromRefusal(refusedWith(Unimplemented)), Supported::No);
        QCOMPARE(supportFromRefusal(refusedWith(InvalidArgument)), Supported::Yes);
        QCOMPARE(supportFromRefusal(refusedWith(Unavailable)), Supported::Unknown);
    }

private:
    static rpc::HomeTunnelStatus statusOf(quint64 revision) {
        rpc::HomeTunnelStatus status;
        status.setRevision(revision);
        return status;
    }
};

QTEST_GUILESS_MAIN(NetworkConversionsTest)
#include "tst_network-conversions.moc"
