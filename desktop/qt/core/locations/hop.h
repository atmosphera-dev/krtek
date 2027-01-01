// SPDX-License-Identifier: GPL-3.0-or-later
// The two servers of a connection, and how the choice of one changes the other.
#pragma once

#include "locations/enums.h"
#include "settings-state.h"

namespace krtek::locations {

relays::LocationChoice chosenFor(Hop hop, const settings::RelayChoice &choice);

// Who may own and run the servers of a hop. The app only changes those of the exit. The entry has its own, from
// the command line or from an older version, and the service uses them as soon as an entry is chosen.
struct HopFilter {
    QStringList providers{}; // empty: all
    relays::Ownership ownership = relays::Ownership::Any;

    bool operator==(const HopFilter &) const = default;
};
HopFilter filterFor(Hop hop, const settings::RelayChoice &choice);

// Whether the traffic enters at this hop. The filters for what the first server has to be able to do are only
// about that one.
bool isFirst(Hop hop, settings::Multihop multihop);

settings::RelayChoice withPlace(settings::RelayChoice choice, Hop hop,
                                const relays::LocationId &place);
// From the menu of a place. A server that the other hop has is taken from it, which gets the place of this one.
settings::RelayChoice withPlaceOrSwapped(settings::RelayChoice choice, Hop hop,
                                         const relays::LocationId &place);
settings::RelayChoice withMultihop(settings::RelayChoice choice, settings::Multihop multihop);

} // namespace krtek::locations
