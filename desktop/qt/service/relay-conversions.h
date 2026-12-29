// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "relay-list.h"
#include "relay-query.h"
#include "rpc-types.h"

namespace krtek::service {

relays::RelayList readRelayList(const rpc::RelayList &list);

relays::LocationId readGeographicLocation(const rpc::GeographicLocationConstraint &location);
// False for a kind of choice that is newer than this version. An empty one means any location.
bool isKnownLocation(const rpc::LocationConstraint &constraint);
relays::LocationChoice readLocation(const rpc::LocationConstraint &constraint);
rpc::LocationConstraint writeLocation(const relays::LocationChoice &location);

// Nothing for a value that this version doesn't know.
std::optional<relays::Ownership> readOwnership(rpc::Ownership ownership);
rpc::Ownership writeOwnership(relays::Ownership ownership);
std::optional<relays::IpVersion> readIpVersion(rpc::IpVersion version);
rpc::IpVersion writeIpVersion(relays::IpVersion version);

QList<relays::CustomList> readCustomLists(const rpc::CustomListSettings &lists);
rpc::CustomList writeCustomList(const relays::CustomList &list);
rpc::NewCustomList writeNewCustomList(const relays::CustomList &list);

selector::Predicate writeQuery(const relays::Query &query);
relays::Partitions readPartitions(const selector::RelayPartitions &partitions);

} // namespace krtek::service
