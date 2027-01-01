// SPDX-License-Identifier: GPL-3.0-or-later
// What is said about the WireGuard tunnel. The wording is that of Android.
#pragma once

#include "catalog.h"
#include "private-networks/conditions.h"
#include "private-networks/types.h"

#include <QDateTime>

namespace krtek::networks {

// "Paused on Burrow", or empty while the tunnel isn't paused.
QString pausedText(const std::optional<TunnelStatus> &status, const Catalog &catalog);

// A group in one line, such as "Ethernet, 10.4.0.0/16".
QString groupText(const ConditionGroup &group, const Catalog &catalog);

// Why WireGuard and local ranges are not blocked. On computers there is only one reason.
QString unprotectedText(const Catalog &catalog);

// What the service can tell besides the status of the tunnel.
struct TunnelSurroundings {
    QDateTime now{};
    // False when this service can't tell which network the computer is on.
    bool observesNetworks = true;
    bool isUnprotected = false;
    // Something in its settings, so the service keeps it off.
    bool isDamaged = false;
};
// The line under "Use WireGuard tunnel".
QString tunnelStatusText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                         const TunnelSurroundings &surroundings, const Catalog &catalog);

// Where the traffic to the ranges of the tunnel goes while the tunnel doesn't carry it.
QString tunnelScopeText(const std::optional<LocalStatus> &status, const Catalog &catalog);

// What a tunnel can't carry of its ranges, or empty if it carries all of them.
QString blockedRangesText(const QStringList &ranges, const QStringList &allowedIps,
                          const Catalog &catalog);
// What stays blocked of its ranges while they go directly, or empty.
QString blockedPublicText(const QStringList &ranges, const Catalog &catalog);

// The value of the row "Auto-switch conditions".
QString conditionsText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                       const Catalog &catalog);
// Whether that value is the pause, which is drawn in green.
bool isPausedByConditions(const Tunnel &tunnel, const std::optional<TunnelStatus> &status);

QString currentNetworkText(const std::optional<CurrentNetwork> &network, const Catalog &catalog);
// What WireGuard does right now, with the saved conditions.
QString liveConditionsText(const Tunnel &tunnel, const std::optional<TunnelStatus> &status,
                           const ConditionsPreview &saved, const Catalog &catalog);
// What saving the changed conditions would do on this network.
QString futureConditionsText(const ConditionsPreview &future, const Tunnel &tunnel,
                             const std::optional<TunnelStatus> &status, const Catalog &catalog);

QString deleteTunnelErrorText(DeleteTunnelError error, const Catalog &catalog);

// The names of the protocols are the same in every language.
QString protocolName(bool amneziaWg);
// Several values in one row, or that there are none.
QString valuesText(const QStringList &values, const Catalog &catalog);

} // namespace krtek::networks
