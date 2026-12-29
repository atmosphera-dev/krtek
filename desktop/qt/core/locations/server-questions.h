// SPDX-License-Identifier: GPL-3.0-or-later
// Which servers fit the settings is decided by the service. The app only asks, and shows the answer.
#pragma once

#include "locations/hop.h"
#include "relay-query.h"

#include <QSet>

namespace krtek::locations {

// What has to be asked for the servers of a hop. Nothing if there is no such hop to choose.
std::optional<relays::Query> questionFor(Hop hop, const settings::Settings &settings);

// The names of the servers that are listed: those that fit, and those that would if they were running or not
// used by the other hop.
QSet<QString> listedServers(const relays::Partitions &answer, settings::Multihop multihop);

} // namespace krtek::locations
