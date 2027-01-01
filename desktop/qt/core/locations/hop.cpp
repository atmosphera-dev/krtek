// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/hop.h"

namespace krtek::locations {
namespace {

relays::LocationChoice settings::RelayChoice::*memberOf(Hop hop) {
    return hop == Hop::Entry ? &settings::RelayChoice::entryLocation
                             : &settings::RelayChoice::location;
}

} // namespace

relays::LocationChoice chosenFor(Hop hop, const settings::RelayChoice &choice) {
    return choice.*memberOf(hop);
}

HopFilter filterFor(Hop hop, const settings::RelayChoice &choice) {
    if (hop == Hop::Entry)
        return {.providers = choice.entryProviders, .ownership = choice.entryOwnership};
    return {.providers = choice.providers, .ownership = choice.ownership};
}

bool isFirst(Hop hop, settings::Multihop multihop) {
    return (hop == Hop::Entry) == (multihop != settings::Multihop::Never);
}

settings::RelayChoice withPlace(settings::RelayChoice choice, Hop hop,
                                const relays::LocationId &place) {
    choice.*memberOf(hop) = place;
    return choice;
}

settings::RelayChoice withPlaceOrSwapped(settings::RelayChoice choice, Hop hop,
                                         const relays::LocationId &place) {
    auto &own = choice.*memberOf(hop);
    auto &other = choice.*memberOf(hop == Hop::Entry ? Hop::Exit : Hop::Entry);
    // Two servers are needed, while a country or a city can have one for each hop.
    if (!place.hostname.isEmpty() && other == place)
        other = own;
    own = place;
    return choice;
}

settings::RelayChoice withMultihop(settings::RelayChoice choice, settings::Multihop multihop) {
    choice.multihop = multihop;
    return choice;
}

} // namespace krtek::locations
