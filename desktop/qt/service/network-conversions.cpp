// SPDX-License-Identifier: GPL-3.0-or-later
#include "network-conversions.h"

#include "private-networks/ip-range.h"
#include "private-networks/wifi-name.h"

#include <QCryptographicHash>
#include <QUuid>

#include <algorithm>

namespace krtek::service {
namespace {

using namespace networks;

// Stores what was read. False if it could not be read.
template <typename To, typename From> bool take(To &to, std::optional<From> from) {
    if (!from)
        return false;
    to = std::move(*from);
    return true;
}

// In lower case. Nothing for what is no id: QUuid also accepts other spellings.
std::optional<QString> readId(const QString &id) {
    const QString normalized = QUuid::fromString(id).toString(QUuid::WithoutBraces);
    return id.toLower() == normalized ? std::optional(normalized) : std::nullopt;
}

bool isLocalRange(const QString &range) {
    return std::holds_alternative<Cidr>(parseLocalCidr(range));
}
bool isPrefix(const QString &text) {
    return parsePrefix(text).has_value();
}
bool isIpv4Prefix(const QString &text) {
    return normalizeIpv4Cidr(text).has_value();
}
bool isAddress(const QString &text) {
    return normalizeAddress(text).has_value();
}

template <typename Names, typename Convert>
std::optional<QList<WifiName>> readWifiNames(const Names &from, Convert convert) {
    QList<WifiName> names;
    for (const auto &each : from) {
        const auto name = convert(each);
        if (!name)
            return {};
        names << *name;
    }
    return names;
}

std::optional<LocalRule> readRule(const rpc::LocalBypassRule &from) {
    LocalRule rule{.name = from.name(), .enabled = from.enabled(), .ranges = from.cidrs()};
    const bool isReadable = take(rule.id, readId(from.id_proto())) &&
                            std::ranges::all_of(rule.ranges, isLocalRange) &&
                            take(rule.wifiNames, readWifiNames(from.ssidIds(), wifiNameFromBytes));
    return isReadable ? std::optional(rule) : std::nullopt;
}

std::optional<SplitDnsPath> readPath(rpc::SplitDnsPathMode mode) {
    switch (mode) {
    case rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_LOCAL:
        return SplitDnsPath::Local;
    case rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_TUNNEL:
        return SplitDnsPath::Tunnel;
    case rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_AUTOMATIC:
        return SplitDnsPath::Automatic;
    }
    return {};
}

rpc::SplitDnsPathMode writePath(SplitDnsPath path) {
    switch (path) {
    case SplitDnsPath::Local:
        return rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_LOCAL;
    case SplitDnsPath::Tunnel:
        return rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_TUNNEL;
    case SplitDnsPath::Automatic:
        return rpc::SplitDnsPathMode::SPLIT_DNS_PATH_MODE_AUTOMATIC;
    }
    Q_UNREACHABLE_RETURN({});
}

std::optional<SplitDns> readSplitDns(const rpc::SplitDnsPolicy &from) {
    SplitDns splitDns{.enabled = from.enabled(), .suffixes = from.suffixes()};
    if (from.hasHomeResolver()) {
        splitDns.resolver = normalizeAddress(from.homeResolver());
        if (!splitDns.resolver)
            return {};
    }
    if (from.hasLocalRuleId()) {
        splitDns.localRuleId = readId(from.localRuleId());
        if (!splitDns.localRuleId)
            return {};
    }
    if (from.hasHomeTunnel()) {
        splitDns.tunnel = SplitDns::Tunnel{};
        if (from.homeTunnel().hasProfileId()) {
            splitDns.tunnel->id = readId(from.homeTunnel().profileId());
            if (!splitDns.tunnel->id)
                return {};
        }
    }
    if (from.hasPathMode()) {
        splitDns.path = readPath(from.pathMode());
        if (!splitDns.path)
            return {};
    }
    return splitDns;
}

std::optional<ConditionMode> readMode(rpc::HomeConditions::Mode mode) {
    switch (mode) {
    case rpc::HomeConditions::Mode::PAUSE_ON_MATCH:
        return ConditionMode::PauseOnMatch;
    case rpc::HomeConditions::Mode::CONNECT_ONLY_ON_MATCH:
        return ConditionMode::ConnectOnlyOnMatch;
    }
    return {};
}

template <typename To, typename From, typename Convert>
std::optional<QList<To>> readAll(const QList<From> &from, Convert convert) {
    QList<To> all;
    for (const auto &each : from) {
        const auto converted = convert(each);
        if (!converted)
            return {};
        all << *converted;
    }
    return all;
}

std::optional<GroupNetwork> readGroupNetwork(rpc::HomeConditionGroup::Network network) {
    switch (network) {
    case rpc::HomeConditionGroup::Network::ANY:
        return GroupNetwork::Any;
    case rpc::HomeConditionGroup::Network::ANY_WIFI:
        return GroupNetwork::AnyWifi;
    case rpc::HomeConditionGroup::Network::WIFI:
        return GroupNetwork::Wifi;
    case rpc::HomeConditionGroup::Network::ETHERNET:
        return GroupNetwork::Ethernet;
    }
    return {};
}

std::optional<ConditionGroup> readGroup(const rpc::HomeConditionGroup &from) {
    ConditionGroup group{.range = from.hasCidr() ? from.cidr() : QString()};
    const bool isReadable =
        take(group.network, readGroupNetwork(from.network())) &&
        (!from.hasSsidHex() || take(group.wifiName, wifiNameFromHex(from.ssidHex()))) &&
        (!from.hasCidr() || isIpv4Prefix(group.range));
    return isReadable ? std::optional(group) : std::nullopt;
}

// Beside groups, the names and ranges are only for clients that don't know groups. A service that
// doesn't know them has nothing else, and there each name and each range is a group.
QList<rpc::HomeConditionGroup> groupsOf(const rpc::HomeConditions &from) {
    QList<rpc::HomeConditionGroup> groups = from.groups();
    if (!groups.isEmpty())
        return groups;
    for (const QString &name : from.ssidHex()) {
        rpc::HomeConditionGroup group;
        group.setNetwork(rpc::HomeConditionGroup::Network::WIFI);
        group.setSsidHex(name);
        groups << group;
    }
    for (const QString &range : from.cidrs()) {
        rpc::HomeConditionGroup group;
        group.setNetwork(rpc::HomeConditionGroup::Network::ANY);
        group.setCidr(range);
        groups << group;
    }
    return groups;
}

std::optional<Conditions> readConditions(const rpc::HomeConditions &from) {
    Conditions conditions{.enabled = from.enabled()};
    const bool isReadable =
        take(conditions.mode, readMode(from.mode())) &&
        take(conditions.groups, readAll<ConditionGroup>(groupsOf(from), readGroup));
    return isReadable ? std::optional(conditions) : std::nullopt;
}

// The service names the keys anew with each import. That name itself stays in here.
QString importIdFor(const QString &secretRef) {
    return QString::fromLatin1(
        QCryptographicHash::hash(secretRef.toUtf8(), QCryptographicHash::Sha256).toHex());
}

std::optional<Tunnel> readTunnel(const rpc::HomeTunnel &from) {
    constexpr uint largest = 0xffff;
    constexpr qsizetype keyLength = 32;
    Tunnel tunnel{
        .enabled = from.enabled(),
        .throughMullvad = from.routeThroughMullvad(),
        .routedRanges = from.routedPrefixes(),
        .allowedIps = from.peerAllowedIps(),
        .addresses = from.addresses(),
        .endpointHost = from.endpointHost(),
        .endpointPort = from.endpointPort(),
        .dnsServers = from.dnsServers(),
        .amneziaWg = from.hasAmnezia(),
    };
    if (from.hasPersistentKeepalive())
        tunnel.persistentKeepalive = from.persistentKeepalive();
    if (from.hasMtu())
        tunnel.mtu = from.mtu();
    const auto secretRef = readId(from.secretRef());
    const bool isReadable =
        secretRef && take(tunnel.id, readId(from.id_proto())) &&
        take(tunnel.conditions, readConditions(valueOf(from, &rpc::HomeTunnel::hasConditions,
                                                       &rpc::HomeTunnel::conditions))) &&
        std::ranges::all_of(tunnel.routedRanges, isPrefix) &&
        std::ranges::all_of(tunnel.allowedIps, isPrefix) &&
        std::ranges::all_of(tunnel.addresses, isPrefix) &&
        std::ranges::all_of(tunnel.dnsServers, isAddress) &&
        from.peerPublicKey().size() == keyLength && tunnel.endpointPort <= largest &&
        tunnel.persistentKeepalive.value_or(0) <= largest && tunnel.mtu.value_or(0) <= largest;
    if (!isReadable)
        return {};
    tunnel.importId = importIdFor(*secretRef);
    return tunnel;
}

// The stored one with this id, to keep what the app doesn't know about it.
template <typename Stored>
std::optional<Stored> findStored(const QList<Stored> &all, const QString &id) {
    const auto found = std::ranges::find_if(all, [&id](const Stored &stored) {
        return stored.id_proto().compare(id, Qt::CaseInsensitive) == 0;
    });
    return found == all.end() ? std::nullopt : std::optional(*found);
}

// Of several with one id in a damaged file, the one that still looks like this rule.
rpc::LocalBypassRule storedRule(const QList<rpc::LocalBypassRule> &all, const LocalRule &rule) {
    const auto same = std::ranges::find_if(
        all, [&rule](const rpc::LocalBypassRule &stored) { return readRule(stored) == rule; });
    return same == all.end() ? findStored(all, rule.id).value_or(rpc::LocalBypassRule()) : *same;
}

rpc::LocalBypassRule writeRule(rpc::LocalBypassRule rule, const LocalRule &from) {
    rule.setId_proto(from.id);
    rule.setName(from.name);
    rule.setEnabled(from.enabled);
    rule.setCidrs(from.ranges);
    QByteArrayList names;
    for (const WifiName &name : from.wifiNames)
        names << wifiNameBytes(name);
    rule.setSsidIds(names);
    return rule;
}

rpc::HomeConditionGroup::Network writeGroupNetwork(GroupNetwork network) {
    switch (network) {
    case GroupNetwork::Any:
        return rpc::HomeConditionGroup::Network::ANY;
    case GroupNetwork::AnyWifi:
        return rpc::HomeConditionGroup::Network::ANY_WIFI;
    case GroupNetwork::Wifi:
        return rpc::HomeConditionGroup::Network::WIFI;
    case GroupNetwork::Ethernet:
        return rpc::HomeConditionGroup::Network::ETHERNET;
    }
    Q_UNREACHABLE_RETURN(rpc::HomeConditionGroup::Network::ANY);
}

// A group has no id. The same one keeps what the app doesn't know about it.
rpc::HomeConditionGroup storedGroup(const QList<rpc::HomeConditionGroup> &all,
                                    const ConditionGroup &group) {
    const auto same = std::ranges::find_if(
        all, [&group](const auto &stored) { return readGroup(stored) == group; });
    return same == all.end() ? rpc::HomeConditionGroup() : *same;
}

rpc::HomeConditionGroup writeGroup(rpc::HomeConditionGroup group, const ConditionGroup &from) {
    group.setNetwork(writeGroupNetwork(from.network));
    group.clearSsidHex();
    if (!from.wifiName.isEmpty())
        group.setSsidHex(from.wifiName);
    group.clearCidr();
    if (!from.range.isEmpty())
        group.setCidr(from.range);
    return group;
}

// What a service reads that doesn't know groups.
struct OldConditions {
    QStringList names;
    QStringList ranges;
};

// Exactly the same conditions, or nothing if there is a group that it has no words for.
std::optional<OldConditions> oldFormOf(const QList<ConditionGroup> &groups) {
    OldConditions old;
    for (const ConditionGroup &group : groups) {
        if (group.network == GroupNetwork::Wifi && group.range.isEmpty())
            old.names << group.wifiName;
        else if (group.network == GroupNetwork::Any && !group.range.isEmpty())
            old.ranges << group.range;
        else
            return {};
    }
    return old;
}

// Nothing if the service doesn't know groups and would lose some of them.
std::optional<rpc::HomeConditions> writeConditions(rpc::HomeConditions conditions,
                                                   const Conditions &from) {
    const bool knowsGroups = !conditions.groups().isEmpty();
    const bool isOld =
        !knowsGroups && !(conditions.ssidHex().isEmpty() && conditions.cidrs().isEmpty());
    conditions.setEnabled(from.enabled);
    conditions.setMode(from.mode == ConditionMode::PauseOnMatch
                           ? rpc::HomeConditions::Mode::PAUSE_ON_MATCH
                           : rpc::HomeConditions::Mode::CONNECT_ONLY_ON_MATCH);
    QList<rpc::HomeConditionGroup> groups;
    for (const ConditionGroup &group : from.groups)
        groups << writeGroup(storedGroup(conditions.groups(), group), group);
    conditions.setGroups(groups);
    // A service that knows groups writes the old form itself. Without any group, what is there would
    // bring the old ones back.
    if (knowsGroups && !groups.isEmpty())
        return conditions;
    const auto old = oldFormOf(from.groups);
    if (!old && isOld)
        return {};
    // Without any conditions, nobody can tell whether the service knows groups. If it doesn't, it
    // refuses to turn on conditions that it can't read, instead of keeping some of them.
    conditions.setSsidHex(old ? old->names : QStringList());
    conditions.setCidrs(old ? old->ranges : QStringList());
    return conditions;
}

std::optional<rpc::HomeTunnel> writeTunnel(rpc::HomeTunnel tunnel, const Tunnel &from) {
    const auto conditions = writeConditions(
        valueOf(tunnel, &rpc::HomeTunnel::hasConditions, &rpc::HomeTunnel::conditions),
        from.conditions);
    if (!conditions)
        return {};
    tunnel.setEnabled(from.enabled);
    tunnel.setRouteThroughMullvad(from.throughMullvad);
    tunnel.setRoutedPrefixes(from.routedRanges);
    tunnel.setConditions(*conditions);
    return tunnel;
}

rpc::SplitDnsPolicy writeSplitDns(rpc::SplitDnsPolicy splitDns, const SplitDns &from) {
    splitDns.setEnabled(from.enabled);
    splitDns.setSuffixes(from.suffixes);
    splitDns.clearHomeResolver();
    if (from.resolver)
        splitDns.setHomeResolver(*from.resolver);
    splitDns.clearLocalRuleId();
    if (from.localRuleId)
        splitDns.setLocalRuleId(*from.localRuleId);
    auto tunnel =
        valueOf(splitDns, &rpc::SplitDnsPolicy::hasHomeTunnel, &rpc::SplitDnsPolicy::homeTunnel);
    splitDns.clearHomeTunnel();
    if (from.tunnel) {
        tunnel.clearProfileId();
        if (from.tunnel->id)
            tunnel.setProfileId(*from.tunnel->id);
        splitDns.setHomeTunnel(tunnel);
    }
    splitDns.clearPathMode();
    if (from.path)
        splitDns.setPathMode(writePath(*from.path));
    return splitDns;
}

std::optional<TunnelPhase> readStatusError(rpc::HomeTunnelStatus::Error error) {
    using From = rpc::HomeTunnelStatus::Error;
    switch (error) {
    case From::CREDENTIALS_UNAVAILABLE:
        return TunnelPhase::KeysUnavailable;
    case From::CARRIER_FAILED:
        return TunnelPhase::Failed;
    case From::WAITING_FOR_MULLVAD:
        return TunnelPhase::WaitingForMullvad;
    case From::UNSPECIFIED:
        break;
    }
    return {};
}

bool readPause(TunnelStatus &status, const rpc::HomeConditionPause &pause) {
    status.phase = TunnelPhase::Paused;
    // A group that is only a name or only a range comes in the form that old clients know.
    if (pause.hasMatchingSsidHex()) {
        status.pauseReason = PauseReason::Group;
        status.pauseGroup.network = GroupNetwork::Wifi;
        return take(status.pauseGroup.wifiName, wifiNameFromHex(pause.matchingSsidHex()));
    }
    if (pause.hasMatchingCidr()) {
        status.pauseReason = PauseReason::Group;
        status.pauseGroup.range = pause.matchingCidr();
        return normalizeIpv4Cidr(status.pauseGroup.range) == status.pauseGroup.range;
    }
    if (pause.hasMatchingGroup()) {
        status.pauseReason = PauseReason::Group;
        return take(status.pauseGroup, readGroup(pause.matchingGroup()));
    }
    status.pauseReason = pause.hasNoMatch() ? PauseReason::NoMatch : PauseReason::Unknown;
    return pause.hasNoMatch() || pause.hasUnknown();
}

bool readPhase(TunnelStatus &status, const rpc::HomeTunnelStatus &from) {
    // The last second that a date of the Electron app could hold.
    constexpr qint64 latest = 8'640'000'000'000;
    if (from.hasInactive()) {
        status.phase = TunnelPhase::Inactive;
    } else if (from.hasConnecting()) {
        status.phase = TunnelPhase::Connecting;
    } else if (from.hasWaitingForNetwork()) {
        status.phase = TunnelPhase::WaitingForNetwork;
    } else if (from.hasLastHandshakeUnixSeconds()) {
        status.phase = TunnelPhase::Connected;
        status.lastHandshake = from.lastHandshakeUnixSeconds();
        return status.lastHandshake >= 1 && status.lastHandshake <= latest;
    } else if (from.hasError()) {
        return take(status.phase, readStatusError(from.error()));
    } else if (from.hasPausedByCondition()) {
        return readPause(status, from.pausedByCondition());
    } else {
        return false;
    }
    return true;
}

Transport readTransport(rpc::HomeConditionNetwork::Transport transport) {
    using From = rpc::HomeConditionNetwork::Transport;
    switch (transport) {
    case From::WIFI:
        return Transport::Wifi;
    case From::ETHERNET:
        return Transport::Ethernet;
    case From::CELLULAR:
        return Transport::Cellular;
    case From::OTHER:
        break;
    }
    return Transport::Other;
}

std::optional<CurrentNetwork> readNetwork(const rpc::HomeConditionNetwork &from) {
    CurrentNetwork network{.transport = readTransport(from.transport()),
                           .addresses = from.addresses()};
    if (from.hasSsidHex()) {
        network.wifiName = wifiNameFromHex(from.ssidHex());
        if (!network.wifiName)
            return {};
    }
    return std::ranges::all_of(network.addresses, isIpv4Prefix) ? std::optional(network)
                                                                : std::nullopt;
}

// For enums with the same values in the same order as in the proto.
template <typename To, typename From> std::optional<To> sameValue(From from, To last) {
    const int value = int(from);
    return value >= 0 && value <= int(last) ? std::optional(To(value)) : std::nullopt;
}

std::optional<ConnectedWifi> readConnectedWifi(const rpc::ConnectedWifi &from) {
    if (from.hasSsid())
        return wifiNameFromBytes(from.ssid());
    if (from.hasUnknown())
        return sameValue(from.unknown(), WifiUnknown::Pending);
    return {};
}

std::optional<RuleStatus> readRuleStatus(const rpc::LocalRuleStatus &from) {
    RuleStatus rule;
    const bool isReadable = take(rule.id, readId(from.id_proto())) &&
                            take(rule.phase, sameValue(from.state(), RulePhase::Forwarding)) &&
                            // Exactly the inactive ones have a reason.
                            from.hasReason() == (rule.phase == RulePhase::Inactive);
    if (!isReadable)
        return {};
    if (from.hasReason() &&
        !take(rule.reason, sameValue(from.reason(), RuleInactive::ObserverUnavailable)))
        return {};
    return rule;
}

std::optional<BlockedDns> readBlockedDns(const rpc::BlockedDnsServer &from) {
    const auto reason = sameValue(from.reason(), BlockedDnsReason::EarlierLookups);
    return reason ? std::optional(BlockedDns{.reason = *reason, .domain = from.domain()})
                  : std::nullopt;
}

ImportError readRefusal(const rpc::HomeImportRefusal &refusal) {
    using From = rpc::HomeImportRefusal::Reason;
    switch (refusal.reason()) {
    case From::TOO_LARGE:
        return {ImportProblem::InputTooLarge, {}};
    case From::DAMAGED:
        return {ImportProblem::LinkDamaged, {}};
    case From::NEWER_FORMAT:
        return {ImportProblem::LinkTooNew, {}};
    case From::SUBSCRIPTION:
        return {ImportProblem::SubscriptionLink, {}};
    case From::ADMIN_LINK:
        return {ImportProblem::AdminLink, {}};
    case From::OTHER_PROTOCOL:
        return {ImportProblem::UnsupportedProtocol, {}};
    case From::AMBIGUOUS:
        return {ImportProblem::SeveralConnections, {}};
    case From::INCOMPLETE:
        return {ImportProblem::NoClientConfiguration, {}};
    case From::INVALID_FIELD:
        if (!refusal.field().isEmpty())
            return {ImportProblem::InvalidSetting, refusal.field(),
                    sameValue(refusal.fault(), SettingFault::Twice).value_or(SettingFault::Wrong)};
        break;
    case From::UNRECOGNIZED:
        break;
    }
    return {ImportProblem::InvalidInput, {}};
}

ImportPreview readPreview(const rpc::HomeImportPreview &from) {
    ImportPreview preview{
        .draftId = from.draft().id_proto(),
        .routedRanges = from.routedPrefixes(),
        .allowedIps = from.peerAllowedIps(),
        .addresses = from.addresses(),
        .endpointHost = from.endpointHost(),
        .endpointPort = from.endpointPort(),
        .dnsServers = from.dnsServers(),
        .dnsSearch = from.dnsSearch(),
        .amneziaWg = from.amneziaWg(),
    };
    if (from.hasPersistentKeepalive())
        preview.persistentKeepalive = from.persistentKeepalive();
    if (from.hasMtu())
        preview.mtu = from.mtu();
    for (const auto &ignored : from.ignored())
        preview.ignored << IgnoredSetting{
            .section = ignored.section(), .key = ignored.key(), .line = ignored.line()};
    return preview;
}

DnsAnswer readDnsAnswer(const rpc::DnsCheckAnswer &from) {
    DnsAnswer answer{
        .ipv6 = from.ipv6(),
        .outcome = sameValue(from.outcome(), DnsOutcome::Blocked).value_or(DnsOutcome::Unavailable),
        .addresses = from.addresses(),
        .latencyMs = from.latencyMs(),
        .route =
            readRoute(valueOf(from, &rpc::DnsCheckAnswer::hasRoute, &rpc::DnsCheckAnswer::route)),
    };
    if (from.hasResponseCode())
        answer.responseCode = from.responseCode();
    // Nothing was asked, so no server may be shown as having been used.
    if (from.hasServer() && answer.outcome != DnsOutcome::Blocked)
        answer.server = from.server();
    return answer;
}

} // namespace

std::optional<Policy> readPolicy(const rpc::LocalNetworkAccess &from, quint64 snapshot) {
    Policy policy{
        .snapshot = snapshot,
        .enabled = from.enabled(),
        .skipLocalRulesForExcludedApps =
            !from.hasSkipLocalRulesForExcludedApps() || from.skipLocalRulesForExcludedApps(),
        .supportsSplitDnsPaths = from.supportsSplitDnsPathModes(),
    };
    const bool isReadable =
        take(policy.rules, readAll<LocalRule>(from.rules(), readRule)) &&
        take(policy.splitDns, readSplitDns(valueOf(from, &rpc::LocalNetworkAccess::hasSplitDns,
                                                   &rpc::LocalNetworkAccess::splitDns))) &&
        take(policy.tunnels, readAll<Tunnel>(from.homeTunnels(), readTunnel));
    return isReadable ? std::optional(policy) : std::nullopt;
}

Result<rpc::LocalNetworkAccess, PolicyError> writePolicy(const rpc::LocalNetworkAccess &stored,
                                                         const Policy &policy) {
    rpc::LocalNetworkAccess changed = stored;
    changed.setEnabled(policy.enabled);
    changed.setSkipLocalRulesForExcludedApps(policy.skipLocalRulesForExcludedApps);
    // Only the service says what it supports.
    changed.setSupportsSplitDnsPathModes(false);
    if (stored.hasSplitDns() || policy.splitDns != SplitDns{})
        changed.setSplitDns(writeSplitDns(valueOf(stored, &rpc::LocalNetworkAccess::hasSplitDns,
                                                  &rpc::LocalNetworkAccess::splitDns),
                                          policy.splitDns));

    QList<rpc::LocalBypassRule> rules;
    for (const LocalRule &rule : policy.rules)
        rules << writeRule(storedRule(stored.rules(), rule), rule);
    changed.setRules(rules);

    QList<rpc::HomeTunnel> tunnels;
    for (const Tunnel &tunnel : policy.tunnels) {
        const auto storedTunnel = findStored(stored.homeTunnels(), tunnel.id);
        if (!storedTunnel)
            return PolicyError::Conflict;
        const auto written = writeTunnel(*storedTunnel, tunnel);
        if (!written)
            return PolicyError::Unsupported;
        tunnels << *written;
    }
    changed.setHomeTunnels(tunnels);
    return changed;
}

std::optional<TunnelStatus> readTunnelStatus(const rpc::HomeTunnelStatus &from) {
    TunnelStatus status{.revision = from.revision(),
                        // One that only a newer service knows is none.
                        .problem = sameValue(from.problem(), TunnelProblem::MullvadNotConnected)
                                       .value_or(TunnelProblem::None)};
    if (status.revision == 0 || !readPhase(status, from))
        return {};
    if (from.hasNetwork()) {
        status.network = readNetwork(from.network());
        if (!status.network)
            return {};
    }
    return status;
}

std::optional<SplitDnsAnswers> readSplitDnsAnswers(const rpc::SplitDnsAnswers &from) {
    // Of a way that only a newer service knows, nothing can be said.
    const auto way = sameValue(from.way(), SplitDnsWay::LikeOtherNames);
    return way ? std::optional(SplitDnsAnswers{*way, from.servers()}) : std::nullopt;
}

LocalStatus readLocalStatus(const rpc::LocalNetworkStatus &from) {
    LocalStatus status{
        .revision = from.revision(),
        .observerAvailable = from.observerAvailable(),
        .splitDns =
            sameValue(from.splitDns(), SplitDnsState::Failed).value_or(SplitDnsState::NotReported),
        .localGuard = sameValue(from.localGuard(), LocalGuard::SeveralCables)
                          .value_or(LocalGuard::NotReported),
    };
    // Another reason is no less serious.
    if (from.hasUnprotected())
        status.unprotected = sameValue(from.unprotected(), Unprotected::VpnPermissionMissing)
                                 .value_or(Unprotected::Interrupted);
    if (from.hasMullvadTable())
        status.mullvadTable = sameValue(from.mullvadTable(), MullvadTableProblem::OwnedByAnother)
                                  .value_or(MullvadTableProblem::Refused);
    status.rangesDirect = from.rangesDirect();
    if (from.hasSplitDnsAnswers())
        status.splitDnsAnswers = readSplitDnsAnswers(from.splitDnsAnswers());
    const bool isReadable =
        take(status.forwarding, sameValue(from.forwarding(), Forwarding::Failed)) &&
        take(status.connectedWifi,
             readConnectedWifi(valueOf(from, &rpc::LocalNetworkStatus::hasCurrentWifi,
                                       &rpc::LocalNetworkStatus::currentWifi))) &&
        take(status.rules, readAll<RuleStatus>(from.rules(), readRuleStatus)) &&
        take(status.blockedDns, readAll<BlockedDns>(from.blockedDns(), readBlockedDns));
    // That something is not blocked is too important to go with the rest.
    return isReadable ? status
                      : LocalStatus{.revision = from.revision(),
                                    .unprotected = status.unprotected,
                                    .mullvadTable = status.mullvadTable};
}

rpc::HomeImportRequest writeImportText(const QByteArray &utf8) {
    rpc::HomeImportConfiguration configuration;
    configuration.setUtf8(utf8);
    rpc::HomeImportRequest request;
    request.setConfiguration(configuration);
    return request;
}

rpc::HomeImportRequest writeManualImport(const ManualTunnel &tunnel) {
    rpc::HomeImportManual manual;
    manual.setPrivateKey(tunnel.privateKey);
    manual.setAddresses(tunnel.addresses);
    manual.setDns(tunnel.dns);
    manual.setMtu(tunnel.mtu);
    manual.setPublicKey(tunnel.publicKey);
    manual.setPresharedKey(tunnel.presharedKey);
    manual.setAllowedIps(tunnel.allowedIps);
    manual.setEndpoint(tunnel.endpoint);
    manual.setKeepalive(tunnel.keepalive);
    rpc::HomeImportRequest request;
    request.setManual(manual);
    return request;
}

rpc::HomeImportConfirm writeConfirmation(const ImportConfirmation &from) {
    rpc::HomeImportDraft draft;
    draft.setId_proto(from.draftId);
    rpc::HomeImportConfirm confirmation;
    confirmation.setDraft(draft);
    if (from.routedRanges) {
        rpc::HomeImportRoutes routes;
        routes.setPrefixes(*from.routedRanges);
        confirmation.setRoutes(routes);
    }
    if (from.splitDns)
        confirmation.setSplitDns(writeSplitDns({}, *from.splitDns));
    return confirmation;
}

Result<ImportPreview, ImportError> readImportResult(const rpc::HomeImportResult &result) {
    if (result.hasRefusal())
        return readRefusal(result.refusal());
    if (result.hasDraft() && result.draft().hasDraft())
        return readPreview(result.draft());
    return ImportError{ImportProblem::Unexpected, {}};
}

Route readRoute(const rpc::ToolRouteInfo &from) {
    Route route{
        .kind = sameValue(from.kind(), RouteKind::SystemDns).value_or(RouteKind::Unknown),
        .blockReason = sameValue(from.blockReason(), BlockReason::NotInAllowedIps)
                           .value_or(BlockReason::Unspecified),
        .captureEpoch = from.captureEpoch(),
        .networkHandle = from.networkHandle(),
    };
    if (from.hasRange())
        route.range = from.range();
    if (from.hasRule())
        route.rule = from.rule();
    if (from.hasSuffix())
        route.suffix = from.suffix();
    if (from.hasRelay())
        route.relay = from.relay();
    if (from.hasInterfaceName())
        route.interfaceName = from.interfaceName();
    if (from.hasWifiName())
        route.wifiName = from.wifiName();
    if (from.hasTransport())
        route.transport = from.transport();
    return route;
}

QList<DnsAnswer> readDnsAnswers(const rpc::DnsCheckResponse &response) {
    QList<DnsAnswer> answers;
    for (const auto &answer : response.answers())
        answers << readDnsAnswer(answer);
    return answers;
}

namespace {

// The word that the service puts beside the code when nothing was saved. They are in
// mullvad-management-interface/src/lib.rs.
template <typename Error> std::optional<Error> saveProblem(const CallError &error) {
    if (error.details == "not_saved_disk_full")
        return Error::DiskFull;
    if (error.details == "not_saved_disk_not_writable")
        return Error::DiskNotWritable;
    if (error.details == "range_used_twice")
        return Error::RangeUsedTwice;
    return {};
}

} // namespace

PolicyError policyError(const CallError &error) {
    if (const auto problem = saveProblem<PolicyError>(error))
        return *problem;
    switch (error.code) {
    case StatusCode::Aborted:
        return PolicyError::Conflict;
    case StatusCode::InvalidArgument:
        return PolicyError::Invalid;
    case StatusCode::Unimplemented:
        return PolicyError::Unsupported;
    default:
        return PolicyError::Failed;
    }
}

DeleteTunnelError deleteTunnelError(const CallError &error) {
    if (const auto problem = saveProblem<DeleteTunnelError>(error))
        return *problem;
    switch (error.code) {
    case StatusCode::Aborted:
        return DeleteTunnelError::Conflict;
    case StatusCode::FailedPrecondition:
        return DeleteTunnelError::InUseBySplitDns;
    case StatusCode::Unimplemented:
        return DeleteTunnelError::Unsupported;
    default:
        return DeleteTunnelError::Failed;
    }
}

ImportError importError(const CallError &error) {
    if (const auto problem = saveProblem<ImportProblem>(error))
        return {*problem, {}};
    switch (error.code) {
    case StatusCode::InvalidArgument:
        return {ImportProblem::InvalidInput, {}};
    case StatusCode::FailedPrecondition:
        return {ImportProblem::PreviewExpired, {}};
    case StatusCode::Aborted:
        return {ImportProblem::PolicyChanged, {}};
    case StatusCode::Unimplemented:
        return {ImportProblem::Unsupported, {}};
    case StatusCode::NoConnection:
    case StatusCode::Unavailable:
    case StatusCode::DeadlineExceeded:
        return {ImportProblem::Unavailable, {}};
    default:
        return {ImportProblem::Unexpected, {}};
    }
}

ToolError toolError(const CallError &error) {
    return error.code == StatusCode::Unimplemented ? ToolError::Unsupported : ToolError::Failed;
}

Supported supportFromRefusal(const CallError &error) {
    switch (error.code) {
    case StatusCode::Unimplemented:
        return Supported::No;
    case StatusCode::InvalidArgument:
        return Supported::Yes;
    default:
        return Supported::Unknown;
    }
}

} // namespace krtek::service
