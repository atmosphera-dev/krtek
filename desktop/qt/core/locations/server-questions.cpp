// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/server-questions.h"

#include "settings/settings-texts.h"

namespace krtek::locations {
namespace {

// The service can't be asked about a custom list.
relays::LocationChoice withoutLists(const relays::LocationChoice &place) {
    return place && place->customList.isEmpty() ? place : std::nullopt;
}

relays::ExitQuery filtersOf(const settings::RelayChoice &choice) {
    return {.providers = choice.providers, .ownership = choice.ownership};
}

relays::EntryQuery entryOf(const settings::Settings &settings,
                           const settings::RelayChoice &choice) {
    return {.general = filtersOf(choice),
            .obfuscation = settings.obfuscation,
            .daita = settings.tunnelOptions.daita,
            .ipVersion = choice.ipVersion};
}

} // namespace

std::optional<relays::Query> questionFor(Hop hop, const settings::Settings &settings) {
    using relays::QueryKind;
    const auto choice = settings::relayChoiceOf(settings.relay);
    relays::Query query{.entry = entryOf(settings, choice)};
    if (choice.multihop == settings::Multihop::Always) {
        query.exit = filtersOf(choice);
        // Each hop without its own place, but with that of the other one.
        if (hop == Hop::Entry) {
            query.kind = QueryKind::MultihopEntry;
            query.exit.location = withoutLists(choice.location);
        } else {
            query.kind = QueryKind::MultihopExit;
            query.entry.general.location = withoutLists(choice.entryLocation);
        }
        return query;
    }
    if (hop == Hop::Entry)
        return {};
    query.kind = choice.multihop == settings::Multihop::WhenNeeded ? QueryKind::AutoHop
                                                                   : QueryKind::SingleHop;
    return query;
}

QSet<QString> listedServers(const relays::Partitions &answer, settings::Multihop multihop) {
    QSet<QString> names;
    for (const auto &match : answer.matches)
        names << match.hostname;
    for (auto discard : answer.discards) {
        discard.inactive = false;
        if (multihop != settings::Multihop::Never)
            discard.conflictWithOtherHop = false;
        if (discard == relays::Discard{.hostname = discard.hostname})
            names << discard.hostname;
    }
    return names;
}

} // namespace krtek::locations
