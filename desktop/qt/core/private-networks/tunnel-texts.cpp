// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/tunnel-texts.h"

#include "private-networks/wifi-name.h"

using namespace Qt::StringLiterals;

namespace krtek::networks {
namespace {

QString pausedOn(const TunnelStatus &status, const Catalog &catalog) {
    if (status.pauseReason == PauseReason::Wifi)
        return wifiNameText(status.pauseMatch);
    if (status.pauseReason == PauseReason::Range)
        return status.pauseMatch;
    if (status.network && status.network->wifiName)
        return wifiNameText(*status.network->wifiName);
    if (status.network && status.network->transport == Transport::Cellular)
        return catalog.text(translatable("wireguard-tunnel-feature", "cellular"));
    return catalog.text(translatable("wireguard-tunnel-feature", "this network"));
}

} // namespace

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

QString policyErrorText(PolicyError error, const Catalog &catalog) {
    switch (error) {
    case PolicyError::Conflict:
    case PolicyError::Failed:
        return catalog.text(
            translatable("local-network-rules-feature", "Could not save the rules. Try again."));
    case PolicyError::Invalid:
        return catalog.text(translatable("local-network-rules-feature",
                                         "Check the name, local addresses and Wi-Fi names."));
    case PolicyError::Unsupported:
        return catalog.text(
            translatable("wireguard-tunnel-feature", "This is not available in this version yet."));
    }
    Q_UNREACHABLE_RETURN({});
}

} // namespace krtek::networks
