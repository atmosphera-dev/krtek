// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/places.h"

#include <QCollator>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::locations {
namespace {

// The whole way to it, because two countries can have a city with the same code.
const Place *find(const QList<Place> &places, const relays::LocationId &id) {
    for (const auto &country : places) {
        if (country.id.country != id.country)
            continue;
        if (country.id == id)
            return &country;
        for (const auto &city : country.places) {
            if (city.id.city != id.city)
                continue;
            if (city.id == id)
                return &city;
            for (const auto &server : city.places) {
                if (server.id == id)
                    return &server;
            }
        }
    }
    return nullptr;
}

// A list can have a server twice: by its own name and with its city.
void addActiveServers(const Place &place, QSet<QString> &names) {
    if (!place.id.hostname.isEmpty() && place.off != Off::Inactive)
        names << place.id.hostname;
    for (const auto &inside : place.places)
        addActiveServers(inside, names);
}

bool hasOnlyOneServer(const Place &place) {
    QSet<QString> names;
    addActiveServers(place, names);
    return names.size() <= 1;
}

// Of a place with others in it.
Off offOf(const Place &place, const Chosen &chosen) {
    const auto &places = place.places;
    if (std::ranges::all_of(places, [](const auto &in) { return in.off == Off::Inactive; }))
        return Off::Inactive;
    if (std::ranges::none_of(places, [](const auto &in) { return in.off == Off::No; }))
        return chosen.otherReason;
    if (chosen.other == place.id && hasOnlyOneServer(place))
        return chosen.otherReason;
    return Off::No;
}

// What is in a place that is off is off for the same reason.
void turnOff(QList<Place> &places, Off reason) {
    for (auto &place : places) {
        place.off = reason;
        turnOff(place.places, reason);
    }
}

void finish(Place &place, const Chosen &chosen) {
    place.off = offOf(place, chosen);
    if (place.off != Off::No)
        turnOff(place.places, place.off);
    place.isChosen = chosen.own == place.id;
    place.isOpen = std::ranges::any_of(
        place.places, [](const auto &inside) { return inside.isChosen || inside.isOpen; });
}

void sort(QList<Place> &places, const QCollator &collator) {
    std::ranges::stable_sort(places, [&](const Place &a, const Place &b) {
        return collator.compare(a.name, b.name) < 0;
    });
}

Place serverPlace(const relays::Relay &relay, const relays::LocationId &city,
                  const Chosen &chosen) {
    Place place{.id = city, .name = relay.hostname};
    place.id.hostname = relay.hostname;
    place.off = !relay.active              ? Off::Inactive
                : chosen.other == place.id ? chosen.otherReason
                                           : Off::No;
    place.isChosen = chosen.own == place.id;
    return place;
}

bool hasText(const Place &place, const QString &text) {
    return place.name.contains(text, Qt::CaseInsensitive);
}

std::optional<Place> found(const Place &place, const QString &text) {
    auto inside = foundPlaces(place.places, text);
    if (inside.isEmpty())
        return hasText(place, text) ? std::optional(place) : std::nullopt;
    auto result = place;
    result.places = std::move(inside);
    result.isOpen = true;
    return result;
}

} // namespace

Chosen chosenPlaces(Hop hop, const settings::RelayChoice &choice) {
    Chosen chosen{.own = chosenFor(hop, choice)};
    // Otherwise the service picks the entry by itself, whatever is stored for it.
    if (choice.multihop != settings::Multihop::Always)
        return chosen;
    const auto otherHop = hop == Hop::Entry ? Hop::Exit : Hop::Entry;
    chosen.other = chosenFor(otherHop, choice);
    if (chosen.other)
        chosen.otherReason = otherHop == Hop::Entry ? Off::Entry : Off::Exit;
    return chosen;
}

QString labelOf(const Place &place, const Catalog &catalog) {
    if (place.off != Off::Entry && place.off != Off::Exit)
        return place.name;
    const auto info = place.off == Off::Entry
                          ? catalog.text(translatable("locations-feature", "Entry"))
                          : catalog.text(translatable("locations-feature", "Exit"));
    return catalog.text(translatable("locations-feature", "%(location)s (%(info)s)"),
                        {{u"location"_s, place.name}, {u"info"_s, info}});
}

QList<Place> countryPlaces(const relays::RelayList &relays, const QSet<QString> &listed,
                           const Chosen &chosen, const Catalog &catalog) {
    const QCollator byName(catalog.locale());
    QCollator byNumber(catalog.locale());
    byNumber.setNumericMode(true);
    QList<Place> countries;
    for (const auto &country : relays.countries) {
        Place place{.id = {.country = country.code}, .name = catalog.location(country.name)};
        for (const auto &city : country.cities) {
            Place inside{.id = {.country = country.code, .city = city.code},
                         .name = catalog.location(city.name)};
            for (const auto &relay : city.relays) {
                if (listed.contains(relay.hostname))
                    inside.places << serverPlace(relay, inside.id, chosen);
            }
            if (inside.places.isEmpty())
                continue;
            sort(inside.places, byNumber);
            finish(inside, chosen);
            place.places << inside;
        }
        if (place.places.isEmpty())
            continue;
        sort(place.places, byName);
        finish(place, chosen);
        countries << place;
    }
    sort(countries, byName);
    return countries;
}

QList<Place> listPlaces(const QList<relays::CustomList> &lists, const QList<Place> &countries,
                        const Chosen &chosen) {
    QList<Place> places;
    for (const auto &list : lists) {
        Place place{.id = {.customList = list.id}, .name = list.name};
        for (const auto &id : list.locations) {
            if (const auto *inside = find(countries, id))
                place.places << *inside;
        }
        const auto inside = place.places;
        finish(place, chosen);
        // The places in a list say for themselves why they are off.
        place.places = inside;
        places << place;
    }
    return places;
}

QList<Place> foundPlaces(const QList<Place> &places, const QString &text) {
    QList<Place> result;
    for (const auto &place : places) {
        if (const auto hit = found(place, text))
            result << *hit;
    }
    return result;
}

QList<Place> recentPlaces(const QList<relays::LocationId> &recents, const QList<Place> &countries,
                          const QList<Place> &lists) {
    constexpr int most = 3;
    QList<Place> result;
    for (const auto &id : recents) {
        const Place *place = nullptr;
        if (id.customList.isEmpty()) {
            place = find(countries, id);
        } else {
            const auto list = std::ranges::find(lists, id, &Place::id);
            place = list == lists.end() ? nullptr : &*list;
        }
        if (place && std::ranges::find(result, id, &Place::id) == result.end())
            result << *place;
        if (result.size() == most)
            break;
    }
    return result;
}

QString parentsText(const Place &place, const QList<Place> &countries) {
    QStringList names;
    if (!place.id.hostname.isEmpty()) {
        if (const auto *city =
                find(countries, {.country = place.id.country, .city = place.id.city}))
            names << city->name;
    }
    if (!place.id.city.isEmpty()) {
        if (const auto *country = find(countries, {.country = place.id.country}))
            names << country->name;
    }
    return names.join(u", "_s);
}

int serverCount(const QList<Place> &places) {
    int count = 0;
    for (const auto &place : places)
        count += place.id.hostname.isEmpty() ? serverCount(place.places) : 1;
    return count;
}

} // namespace krtek::locations
