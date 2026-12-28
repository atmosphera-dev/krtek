// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"
#include "private-networks/types.h"

namespace krtek::networks {

// "Paused on Burrow", or empty while the tunnel isn't paused.
QString pausedText(const std::optional<TunnelStatus> &status, const Catalog &catalog);

// Why WireGuard and local ranges are not blocked. On computers there is only one reason.
QString unprotectedText(const Catalog &catalog);

// Why a change of the settings was not saved.
QString policyErrorText(PolicyError error, const Catalog &catalog);

} // namespace krtek::networks
