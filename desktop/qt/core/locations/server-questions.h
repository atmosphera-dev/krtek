// SPDX-License-Identifier: GPL-3.0-or-later
// Which servers fit the settings is decided by the service. The app only asks, and shows the answer.
#pragma once

#include "locations/hop.h"
#include "relay-query.h"

#include <QSet>

namespace krtek::locations {

// What has to be asked for the servers of a hop. Nothing if there is no such hop to choose.
std::optional<relays::Query> questionFor(Hop hop, const settings::Settings &settings);

// The lists that a question names. Another content of them is another question.
QList<relays::CustomList> listsIn(const relays::Query &question,
                                  const settings::Settings &settings);

// The names of the servers that the other hop needs for itself, however its place is named: by a list, a city
// or the server.
QSet<QString> takenServers(const relays::Partitions &answer);

// The names of the servers that are listed: those that fit, and those that would if they were running or not
// used by the other hop.
QSet<QString> listedServers(const relays::Partitions &answer, settings::Multihop multihop);

// Whether a place can become the one of a hop, from the menu of the other hop. `answer` is about the servers of
// `target`. A server that the other hop has fits as well, because the two are swapped then.
bool canMoveTo(Hop target, const relays::LocationId &place, const settings::RelayChoice &choice,
               const relays::RelayList &relays, const relays::Partitions &answer);

} // namespace krtek::locations
