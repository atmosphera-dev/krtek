// SPDX-License-Identifier: GPL-3.0-or-later
// The two servers of a connection, and how the choice of one changes the other.
#pragma once

#include "locations/enums.h"
#include "settings-state.h"

namespace krtek::locations {

relays::LocationChoice chosenFor(Hop hop, const settings::RelayChoice &choice);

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
