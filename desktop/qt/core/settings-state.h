// SPDX-License-Identifier: GPL-3.0-or-later
// What the service has stored.
#pragma once

#include "private-networks/types.h"
#include "relay-list.h"
#include "tunnel-state.h"

#include <variant>

namespace krtek::settings {
Q_NAMESPACE

enum class Multihop { WhenNeeded, Always, Never };
Q_ENUM_NS(Multihop)

// Which servers may be used.
struct RelayChoice {
    Q_GADGET
    Q_PROPERTY(QStringList providers MEMBER providers)
    Q_PROPERTY(krtek::relays::Ownership ownership MEMBER ownership)
    Q_PROPERTY(krtek::settings::Multihop multihop MEMBER multihop)

public:
    relays::LocationChoice location{};
    relays::LocationChoice entryLocation{};
    QStringList providers{}; // empty: all
    relays::Ownership ownership = relays::Ownership::Any;
    Multihop multihop = Multihop::WhenNeeded;
    std::optional<relays::IpVersion> ipVersion{}; // missing: any
    // Only the command line changes these. They are here so that a change in the app keeps them.
    QStringList allowedIps{};     // empty: all
    QStringList entryProviders{}; // empty: all
    relays::Ownership entryOwnership = relays::Ownership::Any;

    bool operator==(const RelayChoice &) const = default;
};

// A server of the user's own, set up with the command line. The app can only name it. Its private
// key is left out on purpose.
struct CustomRelay {
    Q_GADGET
    Q_PROPERTY(QString host MEMBER host)

public:
    QString host{};

    bool operator==(const CustomRelay &) const = default;
};

// monostate: this version can't read what is stored.
using RelaySettings = std::variant<std::monostate, RelayChoice, CustomRelay>;

// Mullvad's servers, or those of the user. In this and the other settings, Unknown is a value of a newer
// service. The number that it has there is kept, so that a change of something else writes it back.
enum class DnsState { Unknown, Default, Custom };
Q_ENUM_NS(DnsState)

struct DnsOptions {
    Q_GADGET
    Q_PROPERTY(krtek::settings::DnsState state MEMBER state)
    Q_PROPERTY(QStringList addresses MEMBER addresses)
    Q_PROPERTY(bool blockAds MEMBER blockAds)
    Q_PROPERTY(bool blockTrackers MEMBER blockTrackers)
    Q_PROPERTY(bool blockMalware MEMBER blockMalware)
    Q_PROPERTY(bool blockAdultContent MEMBER blockAdultContent)
    Q_PROPERTY(bool blockGambling MEMBER blockGambling)
    Q_PROPERTY(bool blockSocialMedia MEMBER blockSocialMedia)

public:
    DnsState state = DnsState::Default;
    int unknownState = 0;
    QStringList addresses{};
    bool blockAds = false;
    bool blockTrackers = false;
    bool blockMalware = false;
    bool blockAdultContent = false;
    bool blockGambling = false;
    bool blockSocialMedia = false;

    bool operator==(const DnsOptions &) const = default;
};

enum class QuantumResistance { Unknown, On, Off };
Q_ENUM_NS(QuantumResistance)

struct TunnelOptions {
    Q_GADGET
    Q_PROPERTY(uint mtu MEMBER mtu)
    Q_PROPERTY(krtek::settings::QuantumResistance quantumResistance MEMBER quantumResistance)
    Q_PROPERTY(bool daita MEMBER daita)
    Q_PROPERTY(bool enableIpv6 MEMBER enableIpv6)
    Q_PROPERTY(krtek::settings::DnsOptions dns MEMBER dns)

public:
    uint mtu = 0; // 0: the default
    QuantumResistance quantumResistance = QuantumResistance::On;
    bool daita = false;
    bool enableIpv6 = false;
    DnsOptions dns{};

    bool operator==(const TunnelOptions &) const = default;
};

enum class ObfuscationMode { Unknown, Auto, Off, Udp2Tcp, Shadowsocks, Quic, Lwo, WireGuardPort };
Q_ENUM_NS(ObfuscationMode)

// A port of 0 means any.
struct Obfuscation {
    Q_GADGET
    Q_PROPERTY(krtek::settings::ObfuscationMode mode MEMBER mode)
    Q_PROPERTY(uint udp2tcpPort MEMBER udp2tcpPort)
    Q_PROPERTY(uint shadowsocksPort MEMBER shadowsocksPort)
    Q_PROPERTY(uint wireGuardPort MEMBER wireGuardPort)
    Q_PROPERTY(uint lwoPort MEMBER lwoPort)

public:
    ObfuscationMode mode = ObfuscationMode::Auto;
    int unknownMode = 0;
    uint udp2tcpPort = 0;
    uint shadowsocksPort = 0;
    uint wireGuardPort = 0;
    uint lwoPort = 0;

    bool operator==(const Obfuscation &) const = default;
};

// Ways to reach Mullvad's API.
struct Socks5Local {
    QString remoteIp{};
    uint remotePort = 0;
    tunnel::Protocol remoteProtocol = tunnel::Protocol::Unknown;
    uint localPort = 0;
    int unknownProtocol = 0;

    bool operator==(const Socks5Local &) const = default;
};

struct SocksLogin {
    QString username{};
    QString password{};

    bool operator==(const SocksLogin &) const = default;
};

struct Socks5Remote {
    QString ip{};
    uint port = 0;
    std::optional<SocksLogin> login{};

    bool operator==(const Socks5Remote &) const = default;
};

struct Shadowsocks {
    QString ip{};
    uint port = 0;
    QString password{};
    QString cipher{};

    bool operator==(const Shadowsocks &) const = default;
};

using Proxy = std::variant<Socks5Local, Socks5Remote, Shadowsocks>;

enum class BuiltInMethod { Unknown, Direct, Bridges, EncryptedDnsProxy, DomainFronting };
Q_ENUM_NS(BuiltInMethod)

struct AccessMethod {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(bool enabled MEMBER enabled)

public:
    QString id{}; // empty for a method that doesn't exist yet
    QString name{};
    bool enabled = false;
    std::variant<BuiltInMethod, Proxy> method = BuiltInMethod::Unknown;

    bool operator==(const AccessMethod &) const = default;
};

struct AccessMethods {
    Q_GADGET
    Q_PROPERTY(krtek::settings::AccessMethod direct MEMBER direct)
    Q_PROPERTY(krtek::settings::AccessMethod bridges MEMBER bridges)
    Q_PROPERTY(krtek::settings::AccessMethod encryptedDnsProxy MEMBER encryptedDnsProxy)
    Q_PROPERTY(krtek::settings::AccessMethod domainFronting MEMBER domainFronting)
    Q_PROPERTY(QList<krtek::settings::AccessMethod> custom MEMBER custom)

public:
    AccessMethod direct{};
    AccessMethod bridges{};
    AccessMethod encryptedDnsProxy{};
    AccessMethod domainFronting{};
    QList<AccessMethod> custom{};

    bool operator==(const AccessMethods &) const = default;
};

// Custom lists and API methods have names that are used once. Failed: anything else.
enum class NameError { AlreadyExists, Failed };
Q_ENUM_NS(NameError)

struct RelayOverride {
    Q_GADGET
    Q_PROPERTY(QString hostname MEMBER hostname)
    Q_PROPERTY(QString ipv4 MEMBER ipv4)
    Q_PROPERTY(QString ipv6 MEMBER ipv6)

public:
    QString hostname{};
    QString ipv4{};
    QString ipv6{};

    bool operator==(const RelayOverride &) const = default;
};

struct Recents {
    QList<relays::LocationId> entries{};
    QList<relays::LocationId> exits{};

    bool operator==(const Recents &) const = default;
};

struct SplitTunnel {
    Q_GADGET
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(QStringList apps MEMBER apps)

public:
    bool enabled = false;
    QStringList apps{};

    bool operator==(const SplitTunnel &) const = default;
};

struct Settings {
    Q_GADGET
    Q_PROPERTY(bool allowLan MEMBER allowLan)
    Q_PROPERTY(bool autoConnect MEMBER autoConnect)
    Q_PROPERTY(bool lockdownMode MEMBER lockdownMode)
    Q_PROPERTY(bool showBetaReleases MEMBER showBetaReleases)
    Q_PROPERTY(krtek::settings::TunnelOptions tunnelOptions MEMBER tunnelOptions)
    Q_PROPERTY(krtek::settings::Obfuscation obfuscation MEMBER obfuscation)
    Q_PROPERTY(QList<krtek::relays::CustomList> customLists MEMBER customLists)
    Q_PROPERTY(krtek::settings::AccessMethods accessMethods MEMBER accessMethods)
    Q_PROPERTY(QList<krtek::settings::RelayOverride> relayOverrides MEMBER relayOverrides)
    Q_PROPERTY(krtek::settings::SplitTunnel splitTunnel MEMBER splitTunnel)

public:
    bool allowLan = false;
    bool autoConnect = false;
    bool lockdownMode = false;
    bool showBetaReleases = false;
    RelaySettings relay{};
    TunnelOptions tunnelOptions{};
    Obfuscation obfuscation{};
    QList<relays::CustomList> customLists{};
    AccessMethods accessMethods{};
    QList<RelayOverride> relayOverrides{};
    std::optional<Recents> recents{}; // missing: switched off
    SplitTunnel splitTunnel{};
    // Missing if this version can't read what is stored. That must never be shown as "off".
    std::optional<networks::Policy> privateNetworks{};

    bool operator==(const Settings &) const = default;
};

// What the change of the multihop settings in 2026 found. See SplitFilterMigration in the protos.
enum class Migration {
    OneA,
    OneB,
    Two,
    ThreeA,
    ThreeB,
    FourA,
    FourB,
    FiveA,
    FiveB,
    SixA,
    SixB,
    SevenA,
    SevenB,
};
Q_ENUM_NS(Migration)

} // namespace krtek::settings
