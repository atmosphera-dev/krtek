// SPDX-License-Identifier: GPL-3.0-or-later
// The Mullvad tunnel as the service reports it.
#pragma once

#include <QList>
#include <QObject>
#include <QString>

#include <optional>

namespace krtek::tunnel {
Q_NAMESPACE

// "Unknown" is a value that this version doesn't know. It must never pass for one that it does.
enum class Phase { Unknown, Disconnected, Connecting, Connected, Disconnecting, Error };
Q_ENUM_NS(Phase)

enum class AfterDisconnect { Unknown, Nothing, Block, Reconnect };
Q_ENUM_NS(AfterDisconnect)

enum class Protocol { Unknown, Udp, Tcp };
Q_ENUM_NS(Protocol)

enum class Obfuscation { Unknown, Udp2Tcp, Shadowsocks, Quic, Lwo };
Q_ENUM_NS(Obfuscation)

// In the order in which they are shown.
enum class Feature {
    Daita,
    QuantumResistance,
    Multihop,
    MultihopAuto,
    SplitTunneling,
    LockdownMode,
    Udp2Tcp,
    Shadowsocks,
    Quic,
    Lwo,
    WireGuardPort,
    LanSharing,
    DnsContentBlockers,
    CustomDns,
    ServerIpOverride,
    CustomMtu,
    Unknown,
};
Q_ENUM_NS(Feature)

enum class ErrorCause {
    Unknown,
    AuthFailed,
    Ipv6Unavailable,
    SetFirewallPolicyError,
    SetDnsError,
    StartTunnelError,
    CreateTunnelDeviceError,
    TunnelParameterError,
    IsOffline,
    SplitTunnelError,
    NeedFullDiskPermissions,
};
Q_ENUM_NS(ErrorCause)

enum class AuthFailure { Unknown, InvalidAccount, ExpiredAccount, TooManyConnections };
Q_ENUM_NS(AuthFailure)

enum class ParameterError {
    Unknown,
    NoMatchingRelay,
    NoMatchingBridgeRelay,
    CustomTunnelHostResolution,
    Ipv4Unavailable,
    Ipv6Unavailable,
};
Q_ENUM_NS(ParameterError)

enum class FirewallErrorKind { Unknown, Generic, Locked };
Q_ENUM_NS(FirewallErrorKind)

struct FirewallError {
    Q_GADGET
    Q_PROPERTY(krtek::tunnel::FirewallErrorKind kind MEMBER kind)
    Q_PROPERTY(QString lockName MEMBER lockName)
    Q_PROPERTY(uint lockPid MEMBER lockPid)

public:
    FirewallErrorKind kind = FirewallErrorKind::Unknown;
    // The program that holds the lock, only with Locked.
    QString lockName{};
    uint lockPid = 0;

    bool operator==(const FirewallError &) const = default;
};

struct ErrorDetails {
    Q_GADGET
    Q_PROPERTY(krtek::tunnel::ErrorCause cause MEMBER cause)
    Q_PROPERTY(krtek::tunnel::AuthFailure authFailure MEMBER authFailure)
    Q_PROPERTY(krtek::tunnel::ParameterError parameterError MEMBER parameterError)
    Q_PROPERTY(krtek::tunnel::FirewallError policyError MEMBER policyError)

public:
    ErrorCause cause = ErrorCause::Unknown;
    AuthFailure authFailure = AuthFailure::Unknown;          // with AuthFailed
    ParameterError parameterError = ParameterError::Unknown; // with TunnelParameterError
    FirewallError policyError{};                             // with SetFirewallPolicyError
    std::optional<int> osError{};                            // with CreateTunnelDeviceError
    // If it is there, the service could not even block the traffic.
    std::optional<FirewallError> blockingError{};

    bool operator==(const ErrorDetails &) const = default;
};

// Empty texts are missing ones.
struct Location {
    Q_GADGET
    Q_PROPERTY(QString ipv4 MEMBER ipv4)
    Q_PROPERTY(QString ipv6 MEMBER ipv6)
    Q_PROPERTY(QString country MEMBER country)
    Q_PROPERTY(QString city MEMBER city)
    Q_PROPERTY(QString hostname MEMBER hostname)
    Q_PROPERTY(QString entryHostname MEMBER entryHostname)
    Q_PROPERTY(double latitude MEMBER latitude)
    Q_PROPERTY(double longitude MEMBER longitude)
    Q_PROPERTY(bool mullvadExitIp MEMBER mullvadExitIp)

public:
    QString ipv4{};
    QString ipv6{};
    QString country{};
    QString city{};
    QString hostname{};
    QString entryHostname{};
    double latitude = 0;
    double longitude = 0;
    bool mullvadExitIp = false;

    bool operator==(const Location &) const = default;
};

struct Endpoint {
    Q_GADGET
    Q_PROPERTY(QString address MEMBER address)
    Q_PROPERTY(krtek::tunnel::Protocol protocol MEMBER protocol)

public:
    QString address{}; // with the port
    Protocol protocol = Protocol::Unknown;

    bool operator==(const Endpoint &) const = default;
};

struct ObfuscationEndpoint {
    Q_GADGET
    Q_PROPERTY(krtek::tunnel::Endpoint endpoint MEMBER endpoint)
    Q_PROPERTY(krtek::tunnel::Obfuscation type MEMBER type)

public:
    Endpoint endpoint{};
    Obfuscation type = Obfuscation::Unknown;

    bool operator==(const ObfuscationEndpoint &) const = default;
};

// The server in use, and the way to it.
struct Relay {
    Q_GADGET
    Q_PROPERTY(krtek::tunnel::Endpoint endpoint MEMBER endpoint)
    Q_PROPERTY(bool quantumResistant MEMBER quantumResistant)
    Q_PROPERTY(bool daita MEMBER daita)

public:
    Endpoint endpoint{};
    bool quantumResistant = false;
    bool daita = false;
    std::optional<ObfuscationEndpoint> obfuscation{};
    std::optional<Endpoint> entry{}; // with multihop
    std::optional<Location> location{};

    bool operator==(const Relay &) const = default;
};

struct State {
    Q_GADGET
    Q_PROPERTY(krtek::tunnel::Phase phase MEMBER phase)
    Q_PROPERTY(bool lockedDown MEMBER lockedDown)
    Q_PROPERTY(krtek::tunnel::AfterDisconnect afterDisconnect MEMBER afterDisconnect)
    Q_PROPERTY(QList<krtek::tunnel::Feature> features MEMBER features)
    Q_PROPERTY(krtek::tunnel::ErrorDetails error MEMBER error)

public:
    Phase phase = Phase::Unknown;
    std::optional<Location> location{}; // own place, with Disconnected and Disconnecting
    bool lockedDown = false;            // with Disconnected
    AfterDisconnect afterDisconnect = AfterDisconnect::Unknown; // with Disconnecting
    std::optional<Relay> relay{}; // always with Connected, and with Connecting once it is known
    QList<Feature> features{};    // with Connecting and Connected, as the service sorts them
    ErrorDetails error{};         // with Error

    bool operator==(const State &) const = default;
};

// Who asked to disconnect. The service writes it to its log.
enum class DisconnectSource {
    DisconnectButton,
    ExpiredAccount,
    LoginUnblock,
    DeviceRevoked,
    QuitButton,
    TrayDisconnect,
    TrayDisconnectQuit,
};
Q_ENUM_NS(DisconnectSource)

// As the service gets it: "desktop gui-disconnect-button".
QString sourceText(DisconnectSource source);

} // namespace krtek::tunnel
