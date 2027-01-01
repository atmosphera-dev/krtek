// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/server-questions.h"

#include "locations/custom-lists.h"
#include "settings/settings-texts.h"

namespace krtek::locations {
namespace {

relays::ExitQuery anywhereFor(Hop hop, const settings::RelayChoice &choice) {
    const auto filter = filterFor(hop, choice);
    return {.providers = filter.providers, .ownership = filter.ownership};
}

relays::EntryQuery firstServer(const settings::Settings &settings,
                               const settings::RelayChoice &choice,
                               const relays::ExitQuery &general) {
    return {.general = general,
            .obfuscation = settings.obfuscation,
            .daita = settings.tunnelOptions.daita,
            .ipVersion = choice.ipVersion};
}

QSet<QString> serversIn(const relays::RelayList &relays, const relays::LocationId &place) {
    QSet<QString> names;
    for (const auto &country : relays.countries) {
        if (country.code != place.country)
            continue;
        for (const auto &city : country.cities) {
            if (!place.city.isEmpty() && city.code != place.city)
                continue;
            for (const auto &relay : city.relays) {
                if (place.hostname.isEmpty() || relay.hostname == place.hostname)
                    names << relay.hostname;
            }
        }
    }
    return names;
}

} // namespace

std::optional<relays::Query> questionFor(Hop hop, const settings::Settings &settings) {
    using relays::QueryKind;
    const auto choice = settings::relayChoiceOf(settings.relay);
    const auto exit = anywhereFor(Hop::Exit, choice);
    relays::Query query{.entry = firstServer(settings, choice, exit)};
    if (choice.multihop == settings::Multihop::Always) {
        query.exit = exit;
        // Each hop without its own place, but with that of the other one.
        if (hop == Hop::Entry) {
            query.kind = QueryKind::MultihopEntry;
            query.entry.general = anywhereFor(Hop::Entry, choice);
            query.exit.location = choice.location;
        } else {
            query.kind = QueryKind::MultihopExit;
            // An entry that the service picks by itself has no filter.
            query.entry.general =
                choice.entryLocation ? anywhereFor(Hop::Entry, choice) : relays::ExitQuery();
            query.entry.general.location = choice.entryLocation;
        }
        return query;
    }
    if (hop == Hop::Entry)
        return {};
    query.kind = choice.multihop == settings::Multihop::WhenNeeded ? QueryKind::AutoHop
                                                                   : QueryKind::SingleHop;
    return query;
}

QList<relays::CustomList> listsIn(const relays::Query &question,
                                  const settings::Settings &settings) {
    QList<relays::CustomList> lists;
    for (const auto &place : {question.entry.general.location, question.exit.location}) {
        if (!place)
            continue;
        if (const auto *list = findList(settings.customLists, place->customList))
            lists << *list;
    }
    return lists;
}

QSet<QString> takenServers(const relays::Partitions &answer) {
    QSet<QString> names;
    for (const auto &discard : answer.discards) {
        if (discard.conflictWithOtherHop)
            names << discard.hostname;
    }
    return names;
}

bool canMoveTo(Hop target, const relays::LocationId &place, const settings::RelayChoice &choice,
               const relays::RelayList &relays, const relays::Partitions &answer) {
    QSet<QString> fitting;
    for (const auto &match : answer.matches)
        fitting << match.hostname;
    const auto otherHop = target == Hop::Entry ? Hop::Exit : Hop::Entry;
    if (!place.hostname.isEmpty() && chosenFor(otherHop, choice) == place)
        fitting += takenServers(answer);
    return serversIn(relays, place).intersects(fitting);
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
