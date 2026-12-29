// SPDX-License-Identifier: GPL-3.0-or-later
#include "settings-conversions.h"

#include "network-conversions.h"
#include "relay-conversions.h"
#include "tunnel-conversions.h"

namespace krtek::service {
namespace {

std::optional<settings::Multihop> readMultihop(rpc::WireguardConstraints::Multihop multihop) {
    using From = rpc::WireguardConstraints::Multihop;
    switch (multihop) {
    case From::Auto:
        return settings::Multihop::WhenNeeded;
    case From::Always:
        return settings::Multihop::Always;
    case From::Never:
        return settings::Multihop::Never;
    }
    return {};
}

rpc::WireguardConstraints::Multihop writeMultihop(settings::Multihop multihop) {
    using To = rpc::WireguardConstraints::Multihop;
    switch (multihop) {
    case settings::Multihop::WhenNeeded:
        return To::Auto;
    case settings::Multihop::Always:
        return To::Always;
    case settings::Multihop::Never:
        return To::Never;
    }
    Q_UNREACHABLE_RETURN({});
}

// A value that this version doesn't know makes all of it unreadable. Shown as the default, the next
// change would overwrite it.
settings::RelaySettings readRelaySettings(const rpc::RelaySettings &from) {
    if (from.hasCustom())
        return settings::CustomRelay{.host = from.custom().host()};
    if (!from.hasNormal())
        return {};
    const auto &normal = from.normal();
    const auto wireguard = valueOf(normal, &rpc::NormalRelaySettings::hasWireguardConstraints,
                                   &rpc::NormalRelaySettings::wireguardConstraints);
    const auto ownership = readOwnership(normal.ownership());
    const auto entryOwnership = readOwnership(wireguard.entryOwnership());
    const auto multihop = readMultihop(wireguard.multihop());
    const auto location = valueOf(normal, &rpc::NormalRelaySettings::hasLocation,
                                  &rpc::NormalRelaySettings::location);
    const auto entryLocation = valueOf(wireguard, &rpc::WireguardConstraints::hasEntryLocation,
                                       &rpc::WireguardConstraints::entryLocation);
    if (!ownership || !entryOwnership || !multihop || !isKnownLocation(location) ||
        !isKnownLocation(entryLocation))
        return {};
    settings::RelayChoice choice{
        .location = readLocation(location),
        .entryLocation = readLocation(entryLocation),
        .providers = normal.providers(),
        .ownership = *ownership,
        .multihop = *multihop,
        .allowedIps = wireguard.allowedIps(),
        .entryProviders = wireguard.entryProviders(),
        .entryOwnership = *entryOwnership,
    };
    if (wireguard.hasIpVersion()) {
        choice.ipVersion = readIpVersion(wireguard.ipVersion());
        if (!choice.ipVersion)
            return {};
    }
    return choice;
}

settings::DnsState readDnsState(rpc::DnsOptions::DnsState state) {
    switch (state) {
    case rpc::DnsOptions::DnsState::DEFAULT:
        return settings::DnsState::Default;
    case rpc::DnsOptions::DnsState::CUSTOM:
        return settings::DnsState::Custom;
    }
    return settings::DnsState::Unknown;
}

rpc::DnsOptions::DnsState writeDnsState(const settings::DnsOptions &from) {
    using To = rpc::DnsOptions::DnsState;
    switch (from.state) {
    case settings::DnsState::Unknown:
        return To(from.unknownState);
    case settings::DnsState::Default:
        return To::DEFAULT;
    case settings::DnsState::Custom:
        return To::CUSTOM;
    }
    Q_UNREACHABLE_RETURN({});
}

// The number of a value, if this version doesn't know the value.
template <typename Known, typename Value> int numberOfUnknown(Known known, Value value) {
    return known == Known::Unknown ? int(value) : 0;
}

settings::DnsOptions readDnsOptions(const rpc::DnsOptions &from) {
    const auto state = readDnsState(from.state());
    const auto blockers =
        valueOf(from, &rpc::DnsOptions::hasDefaultOptions, &rpc::DnsOptions::defaultOptions);
    return {
        .state = state,
        .unknownState = numberOfUnknown(state, from.state()),
        .addresses =
            valueOf(from, &rpc::DnsOptions::hasCustomOptions, &rpc::DnsOptions::customOptions)
                .addresses(),
        .blockAds = blockers.blockAds(),
        .blockTrackers = blockers.blockTrackers(),
        .blockMalware = blockers.blockMalware(),
        .blockAdultContent = blockers.blockAdultContent(),
        .blockGambling = blockers.blockGambling(),
        .blockSocialMedia = blockers.blockSocialMedia(),
    };
}

settings::QuantumResistance readQuantumResistance(rpc::QuantumResistantState::State state) {
    switch (state) {
    case rpc::QuantumResistantState::State::ON:
        return settings::QuantumResistance::On;
    case rpc::QuantumResistantState::State::OFF:
        return settings::QuantumResistance::Off;
    }
    return settings::QuantumResistance::Unknown;
}

settings::TunnelOptions readTunnelOptions(const rpc::TunnelOptions &from) {
    return {
        .mtu = valueOf(from, &rpc::TunnelOptions::hasMtu, &rpc::TunnelOptions::mtu),
        // Without a value, the service uses it.
        .quantumResistance =
            readQuantumResistance(valueOf(from, &rpc::TunnelOptions::hasQuantumResistant,
                                          &rpc::TunnelOptions::quantumResistant)
                                      .state()),
        .daita = valueOf(from, &rpc::TunnelOptions::hasDaita, &rpc::TunnelOptions::daita).enabled(),
        .enableIpv6 = from.enableIpv6(),
        .dns = readDnsOptions(
            valueOf(from, &rpc::TunnelOptions::hasDnsOptions, &rpc::TunnelOptions::dnsOptions)),
    };
}

settings::ObfuscationMode readObfuscationMode(rpc::ObfuscationSettings::SelectedObfuscation mode) {
    using enum settings::ObfuscationMode;
    using From = rpc::ObfuscationSettings::SelectedObfuscation;
    switch (mode) {
    case From::AUTO:
        return Auto;
    case From::OFF:
        return Off;
    case From::WIREGUARD_PORT:
        return WireGuardPort;
    case From::UDP2TCP:
        return Udp2Tcp;
    case From::SHADOWSOCKS:
        return Shadowsocks;
    case From::QUIC:
        return Quic;
    case From::LWO:
        return Lwo;
    }
    return Unknown;
}

rpc::ObfuscationSettings::SelectedObfuscation
writeObfuscationMode(const settings::Obfuscation &from) {
    using enum settings::ObfuscationMode;
    using To = rpc::ObfuscationSettings::SelectedObfuscation;
    switch (from.mode) {
    case Unknown:
        return To(from.unknownMode);
    case Auto:
        return To::AUTO;
    case Off:
        return To::OFF;
    case WireGuardPort:
        return To::WIREGUARD_PORT;
    case Udp2Tcp:
        return To::UDP2TCP;
    case Shadowsocks:
        return To::SHADOWSOCKS;
    case Quic:
        return To::QUIC;
    case Lwo:
        return To::LWO;
    }
    Q_UNREACHABLE_RETURN({});
}

// The four ways that have only a port.
template <typename Part> uint readPort(const Part &part) {
    return valueOf(part, &Part::hasPort, &Part::port);
}
template <typename Part> Part writePort(uint port) {
    Part part;
    if (port != 0)
        part.setPort(port);
    return part;
}

settings::Obfuscation readObfuscation(const rpc::ObfuscationSettings &from) {
    const auto mode = readObfuscationMode(from.selectedObfuscation());
    return {
        .mode = mode,
        .unknownMode = numberOfUnknown(mode, from.selectedObfuscation()),
        .udp2tcpPort = readPort(valueOf(from, &rpc::ObfuscationSettings::hasUdp2tcp,
                                        &rpc::ObfuscationSettings::udp2tcp)),
        .shadowsocksPort = readPort(valueOf(from, &rpc::ObfuscationSettings::hasShadowsocks,
                                            &rpc::ObfuscationSettings::shadowsocks)),
        .wireGuardPort = readPort(valueOf(from, &rpc::ObfuscationSettings::hasWireguardPort,
                                          &rpc::ObfuscationSettings::wireguardPort)),
        .lwoPort = readPort(
            valueOf(from, &rpc::ObfuscationSettings::hasLwo, &rpc::ObfuscationSettings::lwo)),
    };
}

std::optional<settings::Proxy> readProxy(const rpc::CustomProxy &from) {
    if (from.hasSocks5local()) {
        const auto &local = from.socks5local();
        const auto protocol = readProtocol(local.remoteTransportProtocol());
        return settings::Socks5Local{
            .remoteIp = local.remoteIp(),
            .remotePort = local.remotePort(),
            .remoteProtocol = protocol,
            .localPort = local.localPort(),
            .unknownProtocol = numberOfUnknown(protocol, local.remoteTransportProtocol())};
    }
    if (from.hasSocks5remote()) {
        const auto &remote = from.socks5remote();
        settings::Socks5Remote proxy{.ip = remote.ip(), .port = remote.port()};
        if (remote.hasAuth())
            proxy.login = {.username = remote.auth().username(),
                           .password = remote.auth().password()};
        return proxy;
    }
    if (from.hasShadowsocks()) {
        const auto &shadowsocks = from.shadowsocks();
        return settings::Shadowsocks{
            .ip = shadowsocks.ip(),
            .port = shadowsocks.port(),
            .password = shadowsocks.password(),
            .cipher = valueOf(shadowsocks, &rpc::Shadowsocks::hasCipher, &rpc::Shadowsocks::cipher)
                          .name()};
    }
    return {};
}

rpc::AccessMethod writeMethod(const settings::AccessMethod &from) {
    rpc::AccessMethod method;
    if (const auto *proxy = std::get_if<settings::Proxy>(&from.method)) {
        method.setCustom(writeProxy(*proxy));
        return method;
    }
    switch (std::get<settings::BuiltInMethod>(from.method)) {
    case settings::BuiltInMethod::Unknown:
        break;
    case settings::BuiltInMethod::Direct:
        method.setDirect({});
        break;
    case settings::BuiltInMethod::Bridges:
        method.setBridges({});
        break;
    case settings::BuiltInMethod::EncryptedDnsProxy:
        method.setEncryptedDnsProxy({});
        break;
    case settings::BuiltInMethod::DomainFronting:
        method.setDomainFronting({});
        break;
    }
    return method;
}

std::optional<settings::AccessMethods> readAccessMethods(const rpc::ApiAccessMethodSettings &from) {
    const auto direct = readAccessMethod(valueOf(from, &rpc::ApiAccessMethodSettings::hasDirect,
                                                 &rpc::ApiAccessMethodSettings::direct));
    const auto bridges =
        readAccessMethod(valueOf(from, &rpc::ApiAccessMethodSettings::hasMullvadBridges,
                                 &rpc::ApiAccessMethodSettings::mullvadBridges));
    const auto encryptedDnsProxy =
        readAccessMethod(valueOf(from, &rpc::ApiAccessMethodSettings::hasEncryptedDnsProxy,
                                 &rpc::ApiAccessMethodSettings::encryptedDnsProxy));
    const auto domainFronting =
        readAccessMethod(valueOf(from, &rpc::ApiAccessMethodSettings::hasDomainFronting,
                                 &rpc::ApiAccessMethodSettings::domainFronting));
    if (!direct || !bridges || !encryptedDnsProxy || !domainFronting)
        return {};
    settings::AccessMethods methods{.direct = *direct,
                                    .bridges = *bridges,
                                    .encryptedDnsProxy = *encryptedDnsProxy,
                                    .domainFronting = *domainFronting};
    for (const auto &custom : from.custom()) {
        const auto method = readAccessMethod(custom);
        if (method && std::holds_alternative<settings::Proxy>(method->method))
            methods.custom << *method;
    }
    return methods;
}

template <typename Entry> QList<relays::LocationId> readRecentLocations(const QList<Entry> &from) {
    QList<relays::LocationId> locations;
    for (const auto &entry : from) {
        if (!entry.hasLocation())
            continue;
        if (const auto location = readLocation(entry.location()))
            locations << *location;
    }
    return locations;
}

} // namespace

std::optional<settings::Settings> readSettings(const rpc::Settings &from, quint64 snapshot) {
    const auto accessMethods = readAccessMethods(
        valueOf(from, &rpc::Settings::hasApiAccessMethods, &rpc::Settings::apiAccessMethods));
    if (!accessMethods || !from.hasTunnelOptions())
        return {};
    const auto splitTunnel =
        valueOf(from, &rpc::Settings::hasSplitTunnel, &rpc::Settings::splitTunnel);
    settings::Settings settings{
        .allowLan = from.allowLan(),
        .autoConnect = from.autoConnect(),
        .lockdownMode = from.lockdownMode(),
        .showBetaReleases = from.showBetaReleases(),
        .relay = readRelaySettings(
            valueOf(from, &rpc::Settings::hasRelaySettings, &rpc::Settings::relaySettings)),
        .tunnelOptions = readTunnelOptions(from.tunnelOptions()),
        .obfuscation = readObfuscation(valueOf(from, &rpc::Settings::hasObfuscationSettings,
                                               &rpc::Settings::obfuscationSettings)),
        .customLists = readCustomLists(
            valueOf(from, &rpc::Settings::hasCustomLists, &rpc::Settings::customLists)),
        .accessMethods = *accessMethods,
        .splitTunnel = {.enabled = splitTunnel.enableExclusions(), .apps = splitTunnel.apps()},
        .privateNetworks = readPolicy(valueOf(from, &rpc::Settings::hasLocalNetworkAccess,
                                              &rpc::Settings::localNetworkAccess),
                                      snapshot),
    };
    for (const auto &relay : from.relayOverrides())
        settings.relayOverrides << settings::RelayOverride{
            .hostname = relay.hostname(),
            .ipv4 =
                valueOf(relay, &rpc::RelayOverride::hasIpv4AddrIn, &rpc::RelayOverride::ipv4AddrIn),
            .ipv6 = valueOf(relay, &rpc::RelayOverride::hasIpv6AddrIn,
                            &rpc::RelayOverride::ipv6AddrIn)};
    if (from.hasRecents())
        settings.recents = {.entries = readRecentLocations(from.recents().entries()),
                            .exits = readRecentLocations(from.recents().exits())};
    return settings;
}

rpc::RelaySettings writeRelayChoice(const settings::RelayChoice &choice) {
    rpc::WireguardConstraints wireguard;
    wireguard.setMultihop(writeMultihop(choice.multihop));
    if (choice.ipVersion)
        wireguard.setIpVersion(writeIpVersion(*choice.ipVersion));
    if (choice.entryLocation)
        wireguard.setEntryLocation(writeLocation(choice.entryLocation));
    wireguard.setAllowedIps(choice.allowedIps);
    wireguard.setEntryProviders(choice.entryProviders);
    wireguard.setEntryOwnership(writeOwnership(choice.entryOwnership));

    rpc::NormalRelaySettings normal;
    if (choice.location)
        normal.setLocation(writeLocation(choice.location));
    normal.setWireguardConstraints(wireguard);
    normal.setProviders(choice.providers);
    normal.setOwnership(writeOwnership(choice.ownership));

    rpc::RelaySettings settings;
    settings.setNormal(normal);
    return settings;
}

rpc::ObfuscationSettings writeObfuscation(const settings::Obfuscation &from) {
    using To = rpc::ObfuscationSettings;
    To obfuscation;
    obfuscation.setSelectedObfuscation(writeObfuscationMode(from));
    obfuscation.setUdp2tcp(writePort<To::Udp2TcpObfuscation>(from.udp2tcpPort));
    obfuscation.setShadowsocks(writePort<To::Shadowsocks>(from.shadowsocksPort));
    obfuscation.setWireguardPort(writePort<To::WireguardPort>(from.wireGuardPort));
    obfuscation.setLwo(writePort<To::Lwo>(from.lwoPort));
    return obfuscation;
}

rpc::DnsOptions writeDnsOptions(const settings::DnsOptions &from) {
    rpc::DefaultDnsOptions blockers;
    blockers.setBlockAds(from.blockAds);
    blockers.setBlockTrackers(from.blockTrackers);
    blockers.setBlockMalware(from.blockMalware);
    blockers.setBlockAdultContent(from.blockAdultContent);
    blockers.setBlockGambling(from.blockGambling);
    blockers.setBlockSocialMedia(from.blockSocialMedia);
    rpc::CustomDnsOptions servers;
    servers.setAddresses(from.addresses);

    rpc::DnsOptions options;
    options.setState(writeDnsState(from));
    options.setDefaultOptions(blockers);
    options.setCustomOptions(servers);
    return options;
}

std::optional<settings::AccessMethod> readAccessMethod(const rpc::AccessMethodSetting &from) {
    if (!from.hasId_proto() || !from.hasAccessMethod())
        return {};
    settings::AccessMethod method{
        .id = from.id_proto().value(), .name = from.name(), .enabled = from.enabled()};
    const auto &kind = from.accessMethod();
    if (kind.hasDirect()) {
        method.method = settings::BuiltInMethod::Direct;
    } else if (kind.hasBridges()) {
        method.method = settings::BuiltInMethod::Bridges;
    } else if (kind.hasEncryptedDnsProxy()) {
        method.method = settings::BuiltInMethod::EncryptedDnsProxy;
    } else if (kind.hasDomainFronting()) {
        method.method = settings::BuiltInMethod::DomainFronting;
    } else if (kind.hasCustom()) {
        const auto proxy = readProxy(kind.custom());
        if (!proxy)
            return {};
        method.method = *proxy;
    }
    // Any other way is a newer one, and stays unknown.
    return method;
}

rpc::AccessMethodSetting writeAccessMethod(const settings::AccessMethod &from) {
    rpc::UUID id;
    id.setValue(from.id);
    rpc::AccessMethodSetting setting;
    setting.setId_proto(id);
    setting.setName(from.name);
    setting.setEnabled(from.enabled);
    setting.setAccessMethod(writeMethod(from));
    return setting;
}

rpc::NewAccessMethodSetting writeNewAccessMethod(const settings::AccessMethod &from) {
    rpc::NewAccessMethodSetting setting;
    setting.setName(from.name);
    setting.setEnabled(from.enabled);
    setting.setAccessMethod(writeMethod(from));
    return setting;
}

rpc::CustomProxy writeProxy(const settings::Proxy &from) {
    rpc::CustomProxy proxy;
    if (const auto *local = std::get_if<settings::Socks5Local>(&from)) {
        rpc::Socks5Local socks;
        socks.setRemoteIp(local->remoteIp);
        socks.setRemotePort(local->remotePort);
        socks.setRemoteTransportProtocol(local->remoteProtocol == tunnel::Protocol::Unknown
                                             ? rpc::TransportProtocol(local->unknownProtocol)
                                             : writeProtocol(local->remoteProtocol));
        socks.setLocalPort(local->localPort);
        proxy.setSocks5local(socks);
    } else if (const auto *remote = std::get_if<settings::Socks5Remote>(&from)) {
        rpc::Socks5Remote socks;
        socks.setIp(remote->ip);
        socks.setPort(remote->port);
        if (remote->login) {
            rpc::SocksAuth login;
            login.setUsername(remote->login->username);
            login.setPassword(remote->login->password);
            socks.setAuth(login);
        }
        proxy.setSocks5remote(socks);
    } else if (const auto *encrypted = std::get_if<settings::Shadowsocks>(&from)) {
        rpc::Shadowsocks::Cipher cipher;
        cipher.setName(encrypted->cipher);
        rpc::Shadowsocks shadowsocks;
        shadowsocks.setIp(encrypted->ip);
        shadowsocks.setPort(encrypted->port);
        shadowsocks.setPassword(encrypted->password);
        shadowsocks.setCipher(cipher);
        proxy.setShadowsocks(shadowsocks);
    }
    return proxy;
}

QList<settings::Migration> readMigrations(const rpc::SplitFilterMigration &migration) {
    using enum settings::Migration;
    using From = rpc::SplitFilterMigration::Scenario;
    if (!migration.hasScenario())
        return {};
    switch (migration.scenario()) {
    case From::OneA:
        return {OneA};
    case From::OneB:
        return {OneB};
    case From::Two:
        return {Two};
    case From::ThreeA:
        return {ThreeA};
    case From::ThreeB:
        return {ThreeB};
    case From::FourA:
        return {FourA};
    case From::FourB:
        return {FourB};
    case From::FiveA:
        return {FiveA};
    case From::FiveB:
        return {FiveB};
    case From::SixA:
        return {SixA};
    case From::SixB:
        return {SixB};
    case From::SevenA:
        return {SevenA};
    case From::SevenB:
        return {SevenB};
    }
    return {};
}

settings::NameError nameError(const CallError &error) {
    return error.code == StatusCode::AlreadyExists ? settings::NameError::AlreadyExists
                                                   : settings::NameError::Failed;
}

} // namespace krtek::service
