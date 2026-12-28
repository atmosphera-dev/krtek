// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/policy-change.h"

namespace krtek::networks {

// Today there is one tunnel. More than one is not something this app can show.
std::optional<Tunnel> tunnelOf(const Policy &policy);

// Not when it was imported again: that can be another server, and has other keys.
bool isSameTunnel(const std::optional<Tunnel> &a, const std::optional<Tunnel> &b);

// As on Android, a tunnel that has to be imported again can be turned off, but not on.
bool canSwitchTunnel(const Tunnel &tunnel, const std::optional<TunnelStatus> &status);

// `shown` is the tunnel that the switch belonged to.
PreparedChange prepareTunnelSwitch(const Policy &policy, const Tunnel &shown, bool on);

} // namespace krtek::networks
