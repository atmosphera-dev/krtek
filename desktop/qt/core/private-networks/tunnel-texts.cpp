// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/tunnel-texts.h"

#include "private-networks/editor-texts.h"
#include "private-networks/routed-ranges.h"
#include "private-networks/wifi-name.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

QString pausedOn(const TunnelStatus &status, const Catalog &catalog) {
    if (status.pauseReason == PauseReason::Group)
        return groupText(status.pauseGroup, catalog);
    if (status.network && status.network->wifiName)
        return wifiNameText(*status.network->wifiName);
    if (status.network && status.network->transport == Transport::Cellular)
        return catalog.text(translatable("wireguard-tunnel-feature", "cellular"));
    return catalog.text(translatable("wireguard-tunnel-feature", "this network"));
}

// The phases that read the same everywhere.
QString phaseText(const std::optional<TunnelPhase> &phase, const Catalog &catalog) {
    switch (phase.value_or(TunnelPhase::Inactive)) {
    case TunnelPhase::WaitingForMullvad:
        return catalog.text(translatable("wireguard-tunnel-feature", "Waiting for Mullvad"));
    case TunnelPhase::WaitingForNetwork:
        return catalog.text(translatable("wireguard-tunnel-feature", "Waiting for network"));
    case TunnelPhase::Failed:
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "Can’t start the tunnel. Krtek keeps trying."));
    case TunnelPhase::KeysUnavailable:
        return catalog.text(
            translatable("wireguard-tunnel-feature",
                         "The keys of this tunnel are gone or damaged. Import the configuration "
                         "again."));
    // The service starts it, or has not answered yet and is asked again.
    case TunnelPhase::Inactive:
    case TunnelPhase::Connecting:
    case TunnelPhase::Connected:
    case TunnelPhase::Paused:
        return catalog.text(translatable("wireguard-tunnel-feature", "Connecting..."));
    }
    Q_UNREACHABLE_RETURN({});
}

// Why it doesn't connect yet, instead of the text of its phase.
QString tunnelProblemText(TunnelProblem problem, TunnelPhase phase, const Catalog &catalog) {
    switch (problem) {
    case TunnelProblem::None:
        return phaseText(phase, catalog);
    case TunnelProblem::KeysUnreadable:
        return catalog.text(
            translatable("wireguard-tunnel-feature",
                         "The keys of this tunnel can’t be read now. Krtek keeps trying."));
    case TunnelProblem::ServerNotFound:
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "The server’s name was not found. Krtek keeps trying."));
    case TunnelProblem::NoNetwork:
        return catalog.text(
            translatable("wireguard-tunnel-feature", "There is no network. Krtek keeps trying."));
    case TunnelProblem::NoAnswer:
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "No answer from the server. Krtek keeps trying."));
    case TunnelProblem::SystemRefused:
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "The system refused the tunnel. Krtek keeps trying."));
    case TunnelProblem::ConfigurationUnusable:
        return catalog.text(
            translatable("wireguard-tunnel-feature",
                         "This configuration can’t be used here. Krtek keeps trying."));
    case TunnelProblem::MullvadNotConnected:
        return phaseText(TunnelPhase::WaitingForMullvad, catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

std::optional<TunnelPhase> phaseOf(const std::optional<TunnelStatus> &status) {
    return status ? std::optional(status->phase) : std::nullopt;
}

// The clocks are the same, but a second can start in between.
QString handshakeText(qint64 elapsedSeconds, const Catalog &catalog) {
    const qint64 seconds = std::max<qint64>(elapsedSeconds, 0);
    const qint64 minutes = seconds / 60;
    const qint64 hours = minutes / 60;
    if (hours > 0)
        return catalog.text(
            translatable("wireguard-tunnel-feature", "Connected. Last handshake %(hours)d h ago"),
            {{u"hours"_s, hours}});
    if (minutes > 0)
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "Connected. Last handshake %(minutes)d min ago"),
                            {{u"minutes"_s, minutes}});
    return catalog.text(
        translatable("wireguard-tunnel-feature", "Connected. Last handshake %(seconds)d s ago"),
        {{u"seconds"_s, seconds}});
}

QString transportText(Transport transport, const Catalog &catalog) {
    switch (transport) {
    case Transport::Wifi:
        return catalog.text(translatable("wireguard-tunnel-feature", "Wi-Fi"));
    case Transport::Ethernet:
        return catalog.text(translatable("wireguard-tunnel-feature", "Ethernet"));
    case Transport::Cellular:
        return catalog.text(translatable("wireguard-tunnel-feature", "cellular"));
    case Transport::Other:
        return catalog.text(translatable("wireguard-tunnel-feature", "this network"));
    }
    Q_UNREACHABLE_RETURN({});
}

QString liveStateText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                      const Catalog &catalog) {
    const auto phase = phaseOf(status);
    if (!tunnel.enabled)
        return catalog.text(translatable("wireguard-tunnel-feature", "WireGuard off"));
    if (phase == TunnelPhase::Paused)
        return catalog.text(translatable("wireguard-tunnel-feature", "WireGuard paused"));
    if (phase == TunnelPhase::Connected)
        return catalog.text(translatable("wireguard-tunnel-feature", "WireGuard active"));
    return phaseText(phase, catalog);
}

// Empty for any network, which only stands beside a range.
QString groupNetworkText(const ConditionGroup &group, const Catalog &catalog) {
    switch (group.network) {
    case GroupNetwork::Any:
        return {};
    case GroupNetwork::AnyWifi:
        return transportText(Transport::Wifi, catalog);
    case GroupNetwork::Wifi:
        return wifiNameText(group.wifiName);
    case GroupNetwork::Ethernet:
        return transportText(Transport::Ethernet, catalog);
    }
    Q_UNREACHABLE_RETURN({});
}

// The rest of a large range can be in many pieces.
QString piecesText(const QStringList &pieces) {
    constexpr qsizetype mostShown = 4;
    QStringList shown = pieces.first(std::min(pieces.size(), mostShown));
    if (pieces.size() > mostShown)
        shown << u"..."_s;
    return shown.join(u", "_s);
}

} // namespace

QString groupText(const ConditionGroup &group, const Catalog &catalog) {
    QStringList parts{groupNetworkText(group, catalog), group.range};
    parts.removeAll(QString());
    return parts.join(u", "_s);
}

QString pausedText(const std::optional<TunnelStatus> &status, const Catalog &catalog) {
    if (!status || status->phase != TunnelPhase::Paused)
        return {};
    return catalog.text(translatable("wireguard-tunnel-feature", "Paused on %(network)s"),
                        {{u"network"_s, pausedOn(*status, catalog)}});
}

QString unprotectedText(const Catalog &catalog) {
    return catalog.text(translatable("local-network-rules-feature",
                                     "The system refused Krtek’s firewall rules. Until they are in "
                                     "place, traffic to your WireGuard and local ranges can go out "
                                     "directly."));
}

QString tunnelStatusText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                         const TunnelSurroundings &surroundings, const Catalog &catalog) {
    const auto phase = phaseOf(status);
    if (!tunnel.enabled) {
        // A tunnel that has to be imported again says so while it is off, too.
        return phase == TunnelPhase::KeysUnavailable
                   ? phaseText(phase, catalog)
                   : catalog.text(translatable("wireguard-tunnel-feature", "Off"));
    }
    if (surroundings.isDamaged)
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "A damaged setting keeps this tunnel off. Check its "
                                         "ranges and conditions."));
    if (surroundings.isUnprotected)
        return catalog.text(translatable("wireguard-tunnel-feature", "Not protected"));
    if (phase == TunnelPhase::Connected)
        return handshakeText(surroundings.now.toSecsSinceEpoch() - status->lastHandshake, catalog);
    if (phase == TunnelPhase::Paused)
        return pausedText(status, catalog);
    if (phase == TunnelPhase::WaitingForNetwork && !surroundings.observesNetworks)
        return catalog.text(
            translatable("wireguard-tunnel-feature", "Waiting. Conditions are not available yet."));
    if (phase == TunnelPhase::Connecting || phase == TunnelPhase::Failed)
        return tunnelProblemText(status->problem, *phase, catalog);
    return phaseText(phase, catalog);
}

QString tunnelScopeText(const std::optional<LocalStatus> &status, const Catalog &catalog) {
    if (status && status->unprotected)
        return catalog.text(
            translatable("wireguard-tunnel-feature",
                         "Not protected: traffic to these ranges can go out directly."));
    if (status && status->rangesDirect)
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "Traffic to these ranges goes directly over this network, "
                                         "not through WireGuard."));
    return catalog.text(translatable("wireguard-tunnel-feature",
                                     "If the WireGuard tunnel is off or unavailable, its traffic "
                                     "is blocked."));
}

QString blockedRangesText(const QStringList &ranges, const QStringList &allowedIps,
                          const Catalog &catalog) {
    const QStringList blocked = rangesOutside(ranges, allowedIps);
    if (blocked.isEmpty())
        return {};
    return catalog.text(
        translatable("wireguard-tunnel-feature",
                     "Not in the Allowed IPs of the tunnel, so only blocked: %(ranges)s"),
        {{u"ranges"_s, piecesText(blocked)}});
}

QString blockedPublicText(const QStringList &ranges, const Catalog &catalog) {
    const QStringList blocked = publicParts(ranges);
    if (blocked.isEmpty())
        return {};
    return catalog.text(
        translatable("wireguard-tunnel-feature", "Public addresses stay blocked: %(ranges)s"),
        {{u"ranges"_s, piecesText(blocked)}});
}

QString conditionsText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                       const Catalog &catalog) {
    if (!tunnel.conditions.enabled)
        return catalog.text(translatable("wireguard-tunnel-feature", "Off"));
    if (!tunnel.enabled)
        return catalog.text(translatable("wireguard-tunnel-feature", "WireGuard off"));
    if (isPausedByConditions(tunnel, status))
        return pausedText(status, catalog);
    const qint64 count = tunnel.conditions.groups.size();
    const QString conditions =
        catalog.plural(translatablePlural("wireguard-tunnel-feature", "%(count)d condition",
                                          "%(count)d conditions"),
                       count, {{u"count"_s, count}});
    return phaseOf(status) == TunnelPhase::Connected
               ? catalog.text(translatable("wireguard-tunnel-feature", "Active / %(conditions)s"),
                              {{u"conditions"_s, conditions}})
               : conditions;
}

bool isPausedByConditions(const Tunnel &tunnel, const std::optional<TunnelStatus> &status) {
    return tunnel.conditions.enabled && tunnel.enabled && phaseOf(status) == TunnelPhase::Paused;
}

QString currentNetworkText(const std::optional<CurrentNetwork> &network, const Catalog &catalog) {
    if (!network)
        return phaseText(TunnelPhase::WaitingForNetwork, catalog);
    const QString name = network->wifiName ? wifiNameText(*network->wifiName)
                                           : transportText(network->transport, catalog);
    if (network->addresses.isEmpty())
        return catalog.text(translatable("wireguard-tunnel-feature", "Currently on %(network)s"),
                            {{u"network"_s, name}});
    return catalog.text(
        translatable("wireguard-tunnel-feature", "Currently on %(network)s (%(address)s)"),
        {{u"network"_s, name}, {u"address"_s, network->addresses.first()}});
}

QString liveConditionsText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                           const ConditionsPreview &saved, const Catalog &catalog) {
    const QString actual = liveStateText(tunnel, status, catalog);
    if (!tunnel.conditions.enabled)
        return actual;
    if (saved.match == NetworkMatch::NoMatch)
        return catalog.text(translatable("wireguard-tunnel-feature", "No match")) + u" / "_s +
               actual;
    if (saved.match == NetworkMatch::Unknown)
        return catalog.text(
                   translatable("wireguard-tunnel-feature", "Could not check this network")) +
               u" / "_s + actual;
    return actual;
}

QString futureConditionsText(const ConditionsPreview &future, const Tunnel &tunnel,
                             const std::optional<TunnelStatus> &status, const Catalog &catalog) {
    if (future.match == NetworkMatch::WaitingForNetwork)
        return phaseText(TunnelPhase::WaitingForNetwork, catalog);
    if (!future.connects)
        return catalog.text(
            translatable("wireguard-tunnel-feature", "After saving: WireGuard will pause"));
    if (phaseOf(status) == TunnelPhase::WaitingForMullvad)
        return catalog.text(
            translatable("wireguard-tunnel-feature", "After saving: Waiting for Mullvad"));
    if (tunnel.throughMullvad)
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "After saving: WireGuard can connect through Mullvad"));
    return catalog.text(
        translatable("wireguard-tunnel-feature", "After saving: WireGuard will connect"));
}

QString deleteTunnelErrorText(DeleteTunnelError error, const Catalog &catalog) {
    switch (error) {
    case DeleteTunnelError::Conflict:
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "The WireGuard tunnel or local settings changed. Review "
                                         "your settings and try again."));
    case DeleteTunnelError::InUseBySplitDns:
        return catalog.text(translatable("wireguard-tunnel-feature",
                                         "Split DNS uses the WireGuard tunnel. Change the split "
                                         "DNS path or turn off split DNS before deleting the "
                                         "tunnel."));
    case DeleteTunnelError::Unsupported:
        return catalog.text(
            translatable("wireguard-tunnel-feature", "This is not available in this version yet."));
    case DeleteTunnelError::DiskFull:
        return catalog.text(
            translatable("wireguard-tunnel-feature", "Not deleted: the disk is full."));
    case DeleteTunnelError::DiskNotWritable:
        return catalog.text(
            translatable("wireguard-tunnel-feature", "Not deleted: the disk can’t be written to."));
    case DeleteTunnelError::RangeUsedTwice:
        return problemText(EditorProblem::RangeUsedTwice, catalog);
    case DeleteTunnelError::ServiceAway:
        return catalog.text(
            translatable("wireguard-tunnel-feature",
                         "Krtek’s service does not answer. The tunnel may not be deleted."));
    case DeleteTunnelError::Failed:
        return catalog.text(
            translatable("wireguard-tunnel-feature", "The tunnel was not deleted."));
    }
    Q_UNREACHABLE_RETURN({});
}

QString protocolName(bool amneziaWg) {
    return amneziaWg ? u"AmneziaWG"_s : u"WireGuard"_s;
}

QString valuesText(const QStringList &values, const Catalog &catalog) {
    return values.isEmpty() ? catalog.text(translatable("wireguard-tunnel-feature", "None"))
                            : values.join(u", "_s);
}

} // namespace krtek::networks
