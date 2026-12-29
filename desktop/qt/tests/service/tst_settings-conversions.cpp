// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings-conversions.h"

#include <QMetaEnum>
#include <QProtobufSerializer>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::service;

namespace {

rpc::AccessMethodSetting method(const QString &id, settings::BuiltInMethod kind) {
    return writeAccessMethod({.id = id, .name = id, .enabled = true, .method = kind});
}

// The least that every service sends.
rpc::Settings leastSettings() {
    using enum settings::BuiltInMethod;
    rpc::ApiAccessMethodSettings methods;
    methods.setDirect(method(u"direct"_s, Direct));
    methods.setMullvadBridges(method(u"bridges"_s, Bridges));
    methods.setEncryptedDnsProxy(method(u"dns"_s, EncryptedDnsProxy));
    methods.setDomainFronting(method(u"fronting"_s, DomainFronting));
    rpc::Settings settings;
    settings.setTunnelOptions({});
    settings.setApiAccessMethods(methods);
    return settings;
}

settings::Settings read(const rpc::Settings &settings) {
    return readSettings(settings, 1).value();
}

const settings::RelayChoice choice{
    .location = relays::LocationId{.country = u"se"_s, .city = u"got"_s},
    .entryLocation = relays::LocationId{.customList = u"list"_s},
    .providers = {u"31173"_s},
    .ownership = relays::Ownership::MullvadOwned,
    .multihop = settings::Multihop::Always,
    .ipVersion = relays::IpVersion::V6,
    .allowedIps = {u"192.0.2.0/24"_s},
    .entryProviders = {u"M247"_s},
    .entryOwnership = relays::Ownership::Rented,
};

} // namespace

class SettingsConversionsTest : public QObject {
    Q_OBJECT

private slots:
    void readsWhatIsMissingAsTheDefault() {
        const auto settings = read(leastSettings());
        QCOMPARE(settings.tunnelOptions.quantumResistance, settings::QuantumResistance::On);
        QCOMPARE(settings.obfuscation, settings::Obfuscation());
        QCOMPARE(settings.obfuscation.mode, settings::ObfuscationMode::Auto);
        QVERIFY(!settings.recents);
        QVERIFY(settings.privateNetworks);
        QCOMPARE(settings.privateNetworks->snapshot, 1u);
        QVERIFY(std::holds_alternative<std::monostate>(settings.relay));
        QCOMPARE(settings.accessMethods.bridges.method,
                 decltype(settings::AccessMethod::method)(settings::BuiltInMethod::Bridges));
    }

    // Qt adds a missing part to a message when it is read.
    void doesNotChangeWhatItReads() {
        for (const auto &sent : {leastSettings(), rpc::Settings()}) {
            QProtobufSerializer serializer;
            const QByteArray before = sent.serialize(&serializer);
            readSettings(sent, 1);
            QCOMPARE(sent.serialize(&serializer).toHex(), before.toHex());
        }
    }

    void isNothingWithoutTheParts() {
        QVERIFY(!readSettings({}, 1));
        auto settings = leastSettings();
        settings.clearTunnelOptions();
        QVERIFY(!readSettings(settings, 1));
    }

    void readsTheSwitches() {
        auto from = leastSettings();
        from.setAllowLan(true);
        QCOMPARE(read(from).allowLan, true);
        from.setAutoConnect(true);
        QCOMPARE(read(from).autoConnect, true);
        from.setLockdownMode(true);
        QCOMPARE(read(from).lockdownMode, true);
        QCOMPARE(read(from).showBetaReleases, false);
        from.setShowBetaReleases(true);
        QCOMPARE(read(from).showBetaReleases, true);
    }

    void readsTheTunnelOptions() {
        rpc::QuantumResistantState quantum;
        quantum.setState(rpc::QuantumResistantState::State::OFF);
        rpc::DaitaSettings daita;
        daita.setEnabled(true);
        const settings::DnsOptions dns{.state = settings::DnsState::Custom,
                                       .addresses = {u"10.0.0.1"_s},
                                       .blockAds = true,
                                       .blockGambling = true};
        rpc::TunnelOptions options;
        options.setMtu(1300);
        options.setQuantumResistant(quantum);
        options.setDaita(daita);
        options.setEnableIpv6(true);
        options.setDnsOptions(writeDnsOptions(dns));
        auto from = leastSettings();
        from.setTunnelOptions(options);
        QCOMPARE(read(from).tunnelOptions,
                 (settings::TunnelOptions{.mtu = 1300,
                                          .quantumResistance = settings::QuantumResistance::Off,
                                          .daita = true,
                                          .enableIpv6 = true,
                                          .dns = dns}));
    }

    void keepsEveryDnsBlockerApart() {
        using Options = settings::DnsOptions;
        for (bool Options::*blocker :
             {&Options::blockAds, &Options::blockTrackers, &Options::blockMalware,
              &Options::blockAdultContent, &Options::blockGambling, &Options::blockSocialMedia}) {
            Options options;
            options.*blocker = true;
            rpc::TunnelOptions tunnelOptions;
            tunnelOptions.setDnsOptions(writeDnsOptions(options));
            auto from = leastSettings();
            from.setTunnelOptions(tunnelOptions);
            QCOMPARE(read(from).tunnelOptions.dns, options);
        }
    }

    // A change of something else must not turn it into a value that this version knows.
    void keepsValuesThatItDoesNotKnow() {
        const auto overTheWire = [](auto message) {
            QProtobufSerializer serializer;
            const QByteArray bytes = message.serialize(&serializer);
            message.deserialize(&serializer, bytes);
            return message;
        };
        rpc::DnsOptions dns;
        dns.setState(rpc::DnsOptions::DnsState(9));
        rpc::QuantumResistantState quantum;
        quantum.setState(rpc::QuantumResistantState::State(9));
        rpc::TunnelOptions options;
        options.setDnsOptions(dns);
        options.setQuantumResistant(quantum);
        rpc::ObfuscationSettings obfuscation;
        obfuscation.setSelectedObfuscation(rpc::ObfuscationSettings::SelectedObfuscation(99));
        auto from = leastSettings();
        from.setTunnelOptions(options);
        from.setObfuscationSettings(obfuscation);
        auto settings = read(overTheWire(from));

        QCOMPARE(settings.tunnelOptions.quantumResistance, settings::QuantumResistance::Unknown);
        QCOMPARE(settings.tunnelOptions.dns.state, settings::DnsState::Unknown);
        settings.tunnelOptions.dns.blockAds = true;
        QCOMPARE(int(writeDnsOptions(settings.tunnelOptions.dns).state()), 9);
        QCOMPARE(settings.obfuscation.mode, settings::ObfuscationMode::Unknown);
        settings.obfuscation.lwoPort = 53;
        QCOMPARE(int(writeObfuscation(settings.obfuscation).selectedObfuscation()), 99);
        // The user has chosen another one.
        settings.obfuscation.mode = settings::ObfuscationMode::Auto;
        QCOMPARE(int(writeObfuscation(settings.obfuscation).selectedObfuscation()), 0);

        rpc::Socks5Local socks;
        socks.setRemoteTransportProtocol(rpc::TransportProtocol(9));
        rpc::CustomProxy proxy;
        proxy.setSocks5local(socks);
        rpc::AccessMethod way;
        way.setCustom(proxy);
        auto method = writeAccessMethod({.id = u"id"_s});
        method.setAccessMethod(way);
        const auto known = readAccessMethod(overTheWire(method)).value();
        QCOMPARE(
            std::get<settings::Socks5Local>(std::get<settings::Proxy>(known.method)).remoteProtocol,
            tunnel::Protocol::Unknown);
        QCOMPARE(int(writeAccessMethod(known)
                         .accessMethod()
                         .custom()
                         .socks5local()
                         .remoteTransportProtocol()),
                 9);
    }

    void writesAndReadsTheChoiceOfServers() {
        for (const auto &each : {choice, settings::RelayChoice()}) {
            auto from = leastSettings();
            from.setRelaySettings(writeRelayChoice(each));
            QCOMPARE(read(from).relay, settings::RelaySettings(each));
        }
        // "Any" is a field that isn't there.
        QVERIFY(!writeRelayChoice({}).normal().hasLocation());
        QVERIFY(!writeRelayChoice({}).normal().wireguardConstraints().hasEntryLocation());
        for (const auto multihop : {settings::Multihop::WhenNeeded, settings::Multihop::Never}) {
            auto from = leastSettings();
            from.setRelaySettings(writeRelayChoice({.multihop = multihop}));
            QCOMPARE(std::get<settings::RelayChoice>(read(from).relay).multihop, multihop);
        }
    }

    // Shown as the default, the next change would overwrite it.
    void doesNotGuessAnUnknownChoice() {
        const auto readWith = [](auto change) {
            auto normal = writeRelayChoice(choice).normal();
            change(normal);
            rpc::RelaySettings relay;
            relay.setNormal(normal);
            auto from = leastSettings();
            from.setRelaySettings(relay);
            return read(from).relay.index();
        };
        QCOMPARE(readWith([](auto &) {}), 1u);
        QCOMPARE(readWith([](auto &normal) { normal.setOwnership(rpc::Ownership(9)); }), 0u);
        QCOMPARE(readWith([](auto &normal) {
                     auto constraints = normal.wireguardConstraints();
                     constraints.setMultihop(rpc::WireguardConstraints::Multihop(9));
                     normal.setWireguardConstraints(constraints);
                 }),
                 0u);
        QCOMPARE(readWith([](auto &normal) {
                     auto constraints = normal.wireguardConstraints();
                     constraints.setIpVersion(rpc::IpVersion(9));
                     normal.setWireguardConstraints(constraints);
                 }),
                 0u);
        QCOMPARE(readWith([](auto &normal) {
                     auto constraints = normal.wireguardConstraints();
                     constraints.setEntryOwnership(rpc::Ownership(9));
                     normal.setWireguardConstraints(constraints);
                 }),
                 0u);
        // A choice of a kind that is field 9 of a newer version.
        rpc::LocationConstraint newer;
        QProtobufSerializer serializer;
        QVERIFY(newer.deserialize(&serializer, QByteArray("\x4a\x01x", 3)));
        QCOMPARE(readWith([&](auto &normal) { normal.setLocation(newer); }), 0u);
        QCOMPARE(readWith([&](auto &normal) {
                     auto constraints = normal.wireguardConstraints();
                     constraints.setEntryLocation(newer);
                     normal.setWireguardConstraints(constraints);
                 }),
                 0u);
        QCOMPARE(readWith([](auto &normal) { normal.setLocation(rpc::LocationConstraint()); }), 1u);
    }

    void namesACustomServerWithoutItsKey() {
        rpc::WireguardConfig::TunnelConfig tunnel;
        tunnel.setPrivateKey("canary");
        rpc::WireguardConfig config;
        config.setTunnel(tunnel);
        rpc::CustomRelaySettings custom;
        custom.setHost(u"host.example"_s);
        custom.setConfig(config);
        rpc::RelaySettings relay;
        relay.setCustom(custom);
        auto from = leastSettings();
        from.setRelaySettings(relay);
        QCOMPARE(read(from).relay,
                 settings::RelaySettings(settings::CustomRelay{u"host.example"_s}));
    }

    void writesAndReadsObfuscation() {
        const auto modes = QMetaEnum::fromType<settings::ObfuscationMode>();
        for (int i = 0; i < modes.keyCount(); ++i) {
            const auto mode = settings::ObfuscationMode(modes.value(i));
            if (mode == settings::ObfuscationMode::Unknown)
                continue;
            const settings::Obfuscation obfuscation{.mode = mode,
                                                    .udp2tcpPort = 80,
                                                    .shadowsocksPort = 1234,
                                                    .wireGuardPort = 53,
                                                    .lwoPort = 0};
            auto from = leastSettings();
            from.setObfuscationSettings(writeObfuscation(obfuscation));
            QCOMPARE(read(from).obfuscation, obfuscation);
        }
        QVERIFY(!writeObfuscation({}).udp2tcp().hasPort());
        rpc::ObfuscationSettings newer;
        newer.setSelectedObfuscation(rpc::ObfuscationSettings::SelectedObfuscation(99));
        auto from = leastSettings();
        from.setObfuscationSettings(newer);
        QCOMPARE(read(from).obfuscation.mode, settings::ObfuscationMode::Unknown);
    }

    void writesAndReadsAccessMethods_data() {
        QTest::addColumn<settings::AccessMethod>("accessMethod");
        const auto add = [](const char *name, const auto &way) {
            QTest::newRow(name) << settings::AccessMethod{
                .id = u"id"_s, .name = u"name"_s, .enabled = true, .method = way};
        };
        add("local", settings::Proxy(
                         settings::Socks5Local{u"192.0.2.1"_s, 443, tunnel::Protocol::Tcp, 1080}));
        add("remote", settings::Proxy(settings::Socks5Remote{u"192.0.2.1"_s, 1080, {}}));
        add("remote with login",
            settings::Proxy(settings::Socks5Remote{u"192.0.2.1"_s, 1080,
                                                   settings::SocksLogin{u"user"_s, u"pass"_s}}));
        add("shadowsocks", settings::Proxy(settings::Shadowsocks{u"192.0.2.1"_s, 8388, u"pass"_s,
                                                                 u"aes-256-gcm"_s}));
        add("direct", settings::BuiltInMethod::Direct);
        add("bridges", settings::BuiltInMethod::Bridges);
        add("DNS proxy", settings::BuiltInMethod::EncryptedDnsProxy);
        add("domain fronting", settings::BuiltInMethod::DomainFronting);
    }

    void writesAndReadsAccessMethods() {
        QFETCH(settings::AccessMethod, accessMethod);
        QCOMPARE(readAccessMethod(writeAccessMethod(accessMethod)), accessMethod);
        const auto added = writeNewAccessMethod(accessMethod);
        QCOMPARE(added.name(), accessMethod.name);
        QCOMPARE(added.enabled(), true);
        QCOMPARE(added.accessMethod(), writeAccessMethod(accessMethod).accessMethod());
    }

    void keepsOnlyUsableCustomMethods() {
        QVERIFY(!readAccessMethod({}));
        auto from = leastSettings();
        auto methods = from.apiAccessMethods();
        rpc::AccessMethodSetting newer;
        newer.setId_proto({});
        newer.setAccessMethod({});
        QCOMPARE(readAccessMethod(newer)->method,
                 decltype(settings::AccessMethod::method)(settings::BuiltInMethod::Unknown));
        methods.setCustom(
            {{},
             newer,
             writeAccessMethod({.id = u"id"_s,
                                .name = u"mine"_s,
                                .method = settings::Proxy(settings::Socks5Local())})});
        from.setApiAccessMethods(methods);
        QCOMPARE(read(from).accessMethods.custom.size(), 1);
        QCOMPARE(read(from).accessMethods.custom[0].name, u"mine"_s);
    }

    void readsTheRest() {
        rpc::RelayOverride relayOverride;
        relayOverride.setHostname(u"se-got-wg-001"_s);
        relayOverride.setIpv4AddrIn(u"203.0.113.1"_s);
        rpc::GeographicLocationConstraint country;
        country.setCountry(u"se"_s);
        rpc::LocationConstraint location;
        location.setLocation(country);
        rpc::ExitRecent exit;
        exit.setLocation(location);
        rpc::EntryRecent automatic;
        automatic.setAutomatic({});
        rpc::Recents recents;
        recents.setExits({exit});
        recents.setEntries({automatic});
        rpc::SplitTunnelSettings splitTunnel;
        splitTunnel.setEnableExclusions(true);
        splitTunnel.setApps({u"/usr/bin/app"_s});
        auto from = leastSettings();
        from.setRelayOverrides({relayOverride});
        from.setRecents(recents);
        from.setSplitTunnel(splitTunnel);
        const auto settings = read(from);
        QCOMPARE(settings.relayOverrides,
                 (QList<settings::RelayOverride>{{u"se-got-wg-001"_s, u"203.0.113.1"_s, {}}}));
        QCOMPARE(settings.recents,
                 (settings::Recents{.entries = {}, .exits = {{.country = u"se"_s}}}));
        QCOMPARE(settings.splitTunnel, (settings::SplitTunnel{true, {u"/usr/bin/app"_s}}));
    }

    void doesNotShowUnreadableNetworksAsOff() {
        rpc::HomeTunnel tunnel;
        tunnel.setId_proto(u"no id"_s);
        rpc::LocalNetworkAccess policy;
        policy.setHomeTunnels({tunnel});
        auto from = leastSettings();
        from.setLocalNetworkAccess(policy);
        QVERIFY(!read(from).privateNetworks);
    }

    void readsEveryMigration() {
        QVERIFY(readMigrations({}).isEmpty());
        const auto from = QMetaEnum::fromType<rpc::SplitFilterMigration::Scenario>();
        const auto to = QMetaEnum::fromType<settings::Migration>();
        QCOMPARE(from.keyCount(), 13);
        for (int i = 0; i < from.keyCount(); ++i) {
            rpc::SplitFilterMigration migration;
            migration.setScenario(rpc::SplitFilterMigration::Scenario(from.value(i)));
            QCOMPARE(to.valueToKey(int(readMigrations(migration).value(0))), from.key(i));
        }
    }

    void tellsANameThatExists() {
        QCOMPARE(nameError({.code = StatusCode::AlreadyExists}),
                 settings::NameError::AlreadyExists);
        QCOMPARE(nameError({.code = StatusCode::InvalidArgument}), settings::NameError::Failed);
    }
};

QTEST_GUILESS_MAIN(SettingsConversionsTest)
#include "tst_settings-conversions.moc"
