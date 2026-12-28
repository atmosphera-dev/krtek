// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "rpc-types.h"
#include "tunnel-state.h"

namespace krtek::service {

// Nothing for a state that can't be shown, such as the errors that only Android has.
std::optional<tunnel::State> readTunnelState(const rpc::TunnelState &state);

tunnel::Protocol readProtocol(rpc::TransportProtocol protocol);
rpc::TransportProtocol writeProtocol(tunnel::Protocol protocol);

} // namespace krtek::service
