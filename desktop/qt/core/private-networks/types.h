// SPDX-License-Identifier: GPL-3.0-or-later
// The WireGuard tunnel, the rules for local networks, split DNS and the tools. No type in here can
// hold a WireGuard key, except ManualTunnel, which only travels from the form to the service.
#pragma once

#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>

#include <optional>
#include <variant>

namespace krtek::networks {
Q_NAMESPACE
// QML has to say which enum it means: several of them have an "Unavailable" or a "Tunnel".
Q_CLASSINFO("RegisterEnumClassesUnscoped", "false")

// The exact bytes of a Wi-Fi name as lowercase hex.
using WifiName = QString;

struct LocalRule {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(QStringList ranges MEMBER ranges)
    Q_PROPERTY(QStringList wifiNames MEMBER wifiNames)

public:
    QString id{};
    QString name{};
    bool enabled = false;
    QStringList ranges{};
    QList<WifiName> wifiNames{}; // empty: any network

    bool operator==(const LocalRule &) const = default;
};

enum class SplitDnsPath { Local, Tunnel, Automatic };
Q_ENUM_NS(SplitDnsPath)

struct SplitDns {
    Q_GADGET
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(QStringList suffixes MEMBER suffixes)

public:
    // The tunnel path is chosen. Without an id, no tunnel is.
    struct Tunnel {
        std::optional<QString> id{};

        bool operator==(const Tunnel &) const = default;
    };

    bool enabled = false;
    QStringList suffixes{};
    std::optional<QString> resolver{};
    std::optional<QString> localRuleId{};
    std::optional<Tunnel> tunnel{};
    std::optional<SplitDnsPath> path{}; // missing in old settings, where the others decide

    bool operator==(const SplitDns &) const = default;
};

enum class ConditionMode { PauseOnMatch, ConnectOnlyOnMatch };
Q_ENUM_NS(ConditionMode)

enum class GroupNetwork { Any, AnyWifi, Wifi, Ethernet };
Q_ENUM_NS(GroupNetwork)

// All parts of it have to match.
struct ConditionGroup {
    Q_GADGET
    Q_PROPERTY(krtek::networks::GroupNetwork network MEMBER network)
    Q_PROPERTY(QString wifiName MEMBER wifiName)
    Q_PROPERTY(QString range MEMBER range)

public:
    GroupNetwork network = GroupNetwork::Any;
    WifiName wifiName{}; // exactly with Wifi
    QString range{};     // empty for every address, which Any can't have

    bool operator==(const ConditionGroup &) const = default;
};

inline constexpr qsizetype maxConditionGroups = 32;

struct Conditions {
    Q_GADGET
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(krtek::networks::ConditionMode mode MEMBER mode)
    Q_PROPERTY(QList<krtek::networks::ConditionGroup> groups MEMBER groups)

public:
    bool enabled = false;
    ConditionMode mode = ConditionMode::PauseOnMatch;
    QList<ConditionGroup> groups{}; // one of them is enough

    bool operator==(const Conditions &) const = default;
};

struct Tunnel {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString importId MEMBER importId)
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(bool throughMullvad MEMBER throughMullvad)
    Q_PROPERTY(QStringList routedRanges MEMBER routedRanges)
    Q_PROPERTY(krtek::networks::Conditions conditions MEMBER conditions)
    Q_PROPERTY(QStringList allowedIps MEMBER allowedIps)
    Q_PROPERTY(QStringList addresses MEMBER addresses)
    Q_PROPERTY(QString endpointHost MEMBER endpointHost)
    Q_PROPERTY(uint endpointPort MEMBER endpointPort)
    Q_PROPERTY(QStringList dnsServers MEMBER dnsServers)
    Q_PROPERTY(bool amneziaWg MEMBER amneziaWg)

public:
    QString id{};
    // Another import gives another one, although the tunnel keeps its id.
    QString importId{};
    bool enabled = false;
    bool throughMullvad = false;
    QStringList routedRanges{};
    Conditions conditions{};
    // The rest belongs to the service. Changes to it are ignored when saving.
    QStringList allowedIps{};
    QStringList addresses{};
    QString endpointHost{};
    uint endpointPort = 0;
    QStringList dnsServers{};
    std::optional<uint> persistentKeepalive{};
    std::optional<uint> mtu{};
    bool amneziaWg = false; // instead of plain WireGuard

    bool operator==(const Tunnel &) const = default;
};

struct Policy {
    Q_GADGET
    Q_PROPERTY(quint64 snapshot MEMBER snapshot)
    Q_PROPERTY(bool enabled MEMBER enabled)
    Q_PROPERTY(QList<krtek::networks::LocalRule> rules MEMBER rules)
    Q_PROPERTY(bool skipLocalRulesForExcludedApps MEMBER skipLocalRulesForExcludedApps)
    Q_PROPERTY(krtek::networks::SplitDns splitDns MEMBER splitDns)
    Q_PROPERTY(QList<krtek::networks::Tunnel> tunnels MEMBER tunnels)
    Q_PROPERTY(bool supportsSplitDnsPaths MEMBER supportsSplitDnsPaths)

public:
    // Names the stored settings that this copy was read from. Saving is refused as a conflict when
    // the stored settings are other ones by then. Never 0 in settings that were read.
    quint64 snapshot = 0;
    bool enabled = false;
    QList<LocalRule> rules{};
    bool skipLocalRulesForExcludedApps = true;
    SplitDns splitDns{};
    QList<Tunnel> tunnels{}; // at most one today
    bool supportsSplitDnsPaths = false;

    bool operator==(const Policy &) const = default;
};

enum class Transport { Other, Wifi, Ethernet, Cellular };
Q_ENUM_NS(Transport)

struct CurrentNetwork {
    Q_GADGET
    Q_PROPERTY(krtek::networks::Transport transport MEMBER transport)
    Q_PROPERTY(QStringList addresses MEMBER addresses)

public:
    Transport transport = Transport::Other;
    std::optional<WifiName> wifiName{};
    QStringList addresses{}; // with their prefix length

    bool operator==(const CurrentNetwork &) const = default;
};

enum class TunnelPhase {
    Inactive,
    Connecting,
    Connected,
    KeysUnavailable,
    Failed,
    WaitingForMullvad,
    WaitingForNetwork,
    Paused,
};
Q_ENUM_NS(TunnelPhase)

// Why the tunnel doesn't connect, while the service keeps trying.
enum class TunnelProblem {
    None,
    KeysUnreadable,
    ServerNotFound,
    NoNetwork,
    NoAnswer,
    SystemRefused,
    ConfigurationUnusable,
    MullvadNotConnected,
};
Q_ENUM_NS(TunnelProblem)

enum class PauseReason { Unknown, Group, NoMatch };
Q_ENUM_NS(PauseReason)

struct TunnelStatus {
    Q_GADGET
    Q_PROPERTY(krtek::networks::TunnelPhase phase MEMBER phase)
    Q_PROPERTY(qint64 lastHandshake MEMBER lastHandshake)
    Q_PROPERTY(krtek::networks::PauseReason pauseReason MEMBER pauseReason)
    Q_PROPERTY(krtek::networks::ConditionGroup pauseGroup MEMBER pauseGroup)

public:
    quint64 revision = 0;
    TunnelPhase phase = TunnelPhase::Inactive;
    qint64 lastHandshake = 0;                       // with Connected, in seconds since 1970
    PauseReason pauseReason = PauseReason::Unknown; // with Paused
    ConditionGroup pauseGroup{};                    // with the reason Group
    TunnelProblem problem = TunnelProblem::None;    // with Connecting and Failed
    std::optional<CurrentNetwork> network{};

    bool operator==(const TunnelStatus &) const = default;
};

// Unknown: the service has said something that this version can't read.
enum class Forwarding { NotAvailable, Off, Active, Paused, Failed, Unknown };
Q_ENUM_NS(Forwarding)

enum class WifiUnknown { PermissionMissing, LocationOff, NotOnWifi, MultipleWifi, Pending };
Q_ENUM_NS(WifiUnknown)

// The name of the network in use, or why it isn't known.
using ConnectedWifi = std::variant<WifiUnknown, WifiName>;

enum class RulePhase { Inactive, ConditionsMet, Forwarding };
Q_ENUM_NS(RulePhase)

enum class RuleInactive {
    PolicyOff,
    RuleOff,
    LocalPermissionMissing,
    LocationPermissionMissing,
    BackgroundLocationMissing,
    LocationOff,
    NoEligibleNetwork,
    WaitingForNetworkDetails,
    DifferentWifi,
    WifiNameUnknown,
    MultipleNetworks,
    ObserverUnavailable,
};
Q_ENUM_NS(RuleInactive)

struct RuleStatus {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(krtek::networks::RulePhase phase MEMBER phase)
    Q_PROPERTY(krtek::networks::RuleInactive reason MEMBER reason)

public:
    QString id{};
    RulePhase phase = RulePhase::Inactive;
    RuleInactive reason = RuleInactive::PolicyOff; // with Inactive

    bool operator==(const RuleStatus &) const = default;
};

// Why ranges that should be held are not. Computers only have the first one.
enum class Unprotected { Interrupted, OtherVpn, VpnPermissionMissing };
Q_ENUM_NS(Unprotected)

enum class SplitDnsState { NotReported, Off, Changing, Active, PortInUse, Failed };
Q_ENUM_NS(SplitDnsState)

// Why systemd-resolved may not ask a DNS server: it would get names there that split DNS is for.
enum class BlockedDnsReason { SameDomain, OneLabel, EarlierLookups };
Q_ENUM_NS(BlockedDnsReason)

struct BlockedDns {
    BlockedDnsReason reason = BlockedDnsReason::SameDomain;
    // That the server is also set for, or a name without a dot. Not with EarlierLookups.
    QString domain{};

    bool operator==(const BlockedDns &) const = default;
};

// Who answers the names of split DNS. At home that is not the server in the settings.
enum class SplitDnsWay { Nobody, WireGuard, ThisNetwork, LocalRule, LikeOtherNames };
Q_ENUM_NS(SplitDnsWay)

struct SplitDnsAnswers {
    SplitDnsWay way = SplitDnsWay::Nobody;
    QStringList servers{}; // in the order in which they are asked

    bool operator==(const SplitDnsAnswers &) const = default;
};

// What closes the local networks when this computer moves to another one.
enum class LocalGuard { NotReported, Closed, System, BestEffort, SeveralCables };
Q_ENUM_NS(LocalGuard)

// Why nothing of what Mullvad should block is blocked, whatever its state says.
enum class MullvadTableProblem {
    Refused,        // by the system
    OwnedByAnother, // another program holds the firewall table of this name
};
Q_ENUM_NS(MullvadTableProblem)

struct LocalStatus {
    Q_GADGET
    Q_PROPERTY(bool observerAvailable MEMBER observerAvailable)
    Q_PROPERTY(krtek::networks::Forwarding forwarding MEMBER forwarding)
    Q_PROPERTY(QList<krtek::networks::RuleStatus> rules MEMBER rules)
    Q_PROPERTY(krtek::networks::SplitDnsState splitDns MEMBER splitDns)
    Q_PROPERTY(krtek::networks::LocalGuard localGuard MEMBER localGuard)

public:
    quint64 revision = 0;
    bool observerAvailable = false;
    Forwarding forwarding = Forwarding::Unknown;
    ConnectedWifi connectedWifi = WifiUnknown::Pending;
    QList<RuleStatus> rules{};
    // Also about the ranges of the WireGuard tunnel, even while it is off.
    std::optional<Unprotected> unprotected{};
    SplitDnsState splitDns = SplitDnsState::NotReported;
    LocalGuard localGuard = LocalGuard::NotReported;
    QList<BlockedDns> blockedDns{}; // one for each server
    std::optional<MullvadTableProblem> mullvadTable{};
    // The conditions say that this is home, so the ranges of the tunnel are reached without it. Also
    // while it is switched off.
    bool rangesDirect = false;
    // Missing while split DNS is not in place, and with an older service.
    std::optional<SplitDnsAnswers> splitDnsAnswers{};

    bool operator==(const LocalStatus &) const = default;
};

// The part of it about split DNS.
struct SplitDnsReport {
    SplitDnsState state = SplitDnsState::NotReported;
    QList<BlockedDns> blocked{};
    std::optional<SplitDnsAnswers> answers{};
};
SplitDnsReport splitDnsReport(const std::optional<LocalStatus> &status);

// Unknown until the service has answered.
enum class Supported { Unknown, Yes, No };
Q_ENUM_NS(Supported)

struct Support {
    Q_GADGET
    Q_PROPERTY(krtek::networks::Supported importTunnel MEMBER importTunnel)
    Q_PROPERTY(krtek::networks::Supported deleteTunnel MEMBER deleteTunnel)
    Q_PROPERTY(krtek::networks::Supported ping MEMBER ping)
    Q_PROPERTY(krtek::networks::Supported dnsCheck MEMBER dnsCheck)

public:
    Supported importTunnel = Supported::Unknown;
    Supported deleteTunnel = Supported::Unknown;
    Supported ping = Supported::Unknown;
    Supported dnsCheck = Supported::Unknown;

    bool operator==(const Support &) const = default;
};

// With Failed, nobody knows whether it was saved.
enum class PolicyError {
    Conflict,
    Invalid,
    Unsupported,
    Failed,
    // Nothing was saved.
    DiskFull,
    DiskNotWritable,
    RangeUsedTwice,
};
Q_ENUM_NS(PolicyError)

enum class DeleteTunnelError {
    Conflict,
    InUseBySplitDns,
    Unsupported,
    Failed,
    DiskFull,
    DiskNotWritable,
    RangeUsedTwice,
    ServiceAway,
};
Q_ENUM_NS(DeleteTunnelError)

// The form "Enter manually", as typed. Never store, log or show it anywhere else.
struct ManualTunnel {
    QString privateKey{};
    QString addresses{};
    QString dns{};
    QString mtu{};
    QString publicKey{};
    QString presharedKey{};
    QString allowedIps{};
    QString endpoint{};
    QString keepalive{};
};

struct IgnoredSetting {
    Q_GADGET
    Q_PROPERTY(QString section MEMBER section)
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(uint line MEMBER line)

public:
    QString section{};
    QString key{};
    uint line = 0;

    bool operator==(const IgnoredSetting &) const = default;
};

// What the service read from an import. The keys stay there.
struct ImportPreview {
    Q_GADGET
    Q_PROPERTY(QString draftId MEMBER draftId)
    Q_PROPERTY(QStringList routedRanges MEMBER routedRanges)
    Q_PROPERTY(QStringList allowedIps MEMBER allowedIps)
    Q_PROPERTY(QStringList addresses MEMBER addresses)
    Q_PROPERTY(QString endpointHost MEMBER endpointHost)
    Q_PROPERTY(uint endpointPort MEMBER endpointPort)
    Q_PROPERTY(QStringList dnsServers MEMBER dnsServers)
    Q_PROPERTY(QStringList dnsSearch MEMBER dnsSearch)
    Q_PROPERTY(bool amneziaWg MEMBER amneziaWg)
    Q_PROPERTY(QList<krtek::networks::IgnoredSetting> ignored MEMBER ignored)

public:
    QString draftId{};
    QStringList routedRanges{};
    QStringList allowedIps{};
    QStringList addresses{};
    QString endpointHost{};
    uint endpointPort = 0;
    std::optional<uint> persistentKeepalive{};
    std::optional<uint> mtu{};
    QStringList dnsServers{};
    QStringList dnsSearch{};
    bool amneziaWg = false;
    QList<IgnoredSetting> ignored{};

    bool operator==(const ImportPreview &) const = default;
};

struct ImportConfirmation {
    QString draftId{};
    // Missing accepts the ranges of the preview, an empty list means none.
    std::optional<QStringList> routedRanges{};
    std::optional<SplitDns> splitDns{};
};

enum class ImportProblem {
    InvalidInput,
    InputTooLarge,
    LinkDamaged,
    LinkTooNew,
    SubscriptionLink,
    AdminLink,
    UnsupportedProtocol,
    SeveralConnections,
    NoClientConfiguration,
    InvalidSetting,
    FileUnreadable,
    NoQrCode,
    PictureTooLarge,
    DiskFull,
    DiskNotWritable,
    RangeUsedTwice,
    PreviewExpired,
    PolicyChanged,
    Unsupported,
    Unavailable,
    Unexpected,
};
Q_ENUM_NS(ImportProblem)

enum class SettingFault { Wrong, Missing, Twice };
Q_ENUM_NS(SettingFault)

struct ImportError {
    Q_GADGET
    Q_PROPERTY(krtek::networks::ImportProblem problem MEMBER problem)
    Q_PROPERTY(QString setting MEMBER setting)

public:
    ImportProblem problem = ImportProblem::Unexpected;
    // With InvalidSetting: a fixed name of the service, never something from the configuration.
    QString setting{};
    SettingFault fault = SettingFault::Wrong; // of that setting

    bool operator==(const ImportError &) const = default;
};

enum class RouteKind {
    Unknown,
    WireGuard,
    Local,
    Mullvad,
    Direct,
    Blocked,
    MullvadDns,
    SystemDns,
};
Q_ENUM_NS(RouteKind)

enum class BlockReason {
    Unspecified,
    KillSwitch,
    WaitingForMullvad,
    WireGuardOff,
    WireGuardUnavailable,
    LocalIcmpUnsupported,
    MullvadConnecting,
    MullvadBlocked,
    SplitDnsUnavailable,
    PrivateDns,
    NotInAllowedIps,
};
Q_ENUM_NS(BlockReason)

struct Route {
    Q_GADGET
    Q_PROPERTY(krtek::networks::RouteKind kind MEMBER kind)
    Q_PROPERTY(krtek::networks::BlockReason blockReason MEMBER blockReason)

public:
    RouteKind kind = RouteKind::Unknown;
    BlockReason blockReason = BlockReason::Unspecified;
    std::optional<QString> range{};
    std::optional<QString> rule{};
    std::optional<QString> suffix{};
    std::optional<QString> relay{};
    std::optional<QString> interfaceName{};
    std::optional<QString> wifiName{};
    std::optional<QString> transport{};
    quint64 captureEpoch = 0;
    qint64 networkHandle = 0;

    bool operator==(const Route &) const = default;
};

enum class DnsOutcome { Unavailable, Response, Timeout, Blocked };
Q_ENUM_NS(DnsOutcome)

struct DnsAnswer {
    Q_GADGET
    Q_PROPERTY(bool ipv6 MEMBER ipv6)
    Q_PROPERTY(krtek::networks::DnsOutcome outcome MEMBER outcome)
    Q_PROPERTY(QStringList addresses MEMBER addresses)
    Q_PROPERTY(quint64 latencyMs MEMBER latencyMs)
    Q_PROPERTY(krtek::networks::Route route MEMBER route)

public:
    bool ipv6 = false;
    DnsOutcome outcome = DnsOutcome::Unavailable;
    std::optional<uint> responseCode{};
    QStringList addresses{};
    quint64 latencyMs = 0;
    std::optional<QString> server{};
    Route route{};

    bool operator==(const DnsAnswer &) const = default;
};

enum class ToolError { Unsupported, Failed };
Q_ENUM_NS(ToolError)

// What the page of WireGuard consists of right now. The pages of an import are part of it instead of the
// history, because nothing about an import may outlive it.
enum class WireGuardStep { Nothing, Unavailable, Choices, Tunnel, Paste, File, Manual, Review };
Q_ENUM_NS(WireGuardStep)

// The same for split DNS. Editor and Rule are also the two steps that repair settings without a
// connection.
enum class SplitDnsStep { Nothing, Unavailable, NeedsConnection, Summary, Editor, Rule };
Q_ENUM_NS(SplitDnsStep)

// Everything that can go wrong in an editor of the private networks, or with a switch.
enum class EditorProblem {
    Conflict,
    InvalidRule,
    SaveFailed,
    ServiceAway, // so it may be saved or not
    DiskFull,
    DiskNotWritable,
    RangeUsedTwice,
    Unsupported,
    // Routed ranges
    RangeInvalid,
    DefaultRoute,
    RangeDuplicate,
    RangeIsLocal,
    // Conditions of the tunnel
    WifiNameInvalid,
    ConditionRangeInvalid,
    Duplicate,
    AnyWithoutRange,
    NoCondition,
    // Split DNS
    SplitDnsIncomplete,
    InvalidDomain,
    DuplicateDomain,
    MissingDomain,
    InvalidResolver,
    ConflictingPaths,
    MissingTunnel,
    TunnelCannotReachResolver,
    MissingLocalRule,
    ResolverNotCovered,
};
Q_ENUM_NS(EditorProblem)

using MaybeProblem = std::optional<EditorProblem>;

} // namespace krtek::networks
