// SPDX-License-Identifier: GPL-3.0-or-later
#include "private-networks/tunnel-switch.h"

#include <algorithm>

namespace krtek::networks {

std::optional<Tunnel> tunnelOf(const Policy &policy) {
    return policy.tunnels.size() == 1 ? std::optional(policy.tunnels.first()) : std::nullopt;
}

bool isSameTunnel(const std::optional<Tunnel> &a, const std::optional<Tunnel> &b) {
    return a && b && a->id == b->id && a->importId == b->importId;
}

bool canSwitchTunnel(const Tunnel &tunnel, const std::optional<TunnelStatus> &status) {
    return tunnel.enabled || !status || status->phase != TunnelPhase::KeysUnavailable;
}

PreparedChange prepareTunnelSwitch(const Policy &policy, const Tunnel &shown, bool on) {
    using enum PreparedChange::Kind;
    if (isSameTunnel(tunnelOf(policy), shown)) {
        if (policy.tunnels.first().enabled == on)
            return {.kind = Unchanged};
        Policy changed = policy;
        changed.tunnels.first().enabled = on;
        return {.kind = Change, .policy = changed};
    }
    // Another tunnel is left alone. WireGuard is as good as turned off if that one is off too.
    const bool allOff = std::ranges::none_of(policy.tunnels, &Tunnel::enabled);
    return {.kind = !on && allOff ? Unchanged : Refused};
}

} // namespace krtek::networks
