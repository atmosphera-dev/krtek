// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/connection-details.h"

#include "home/mullvad-rows.h"

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::home {
namespace {

// Obfuscation comes before multihop, because it wraps the connection to the entry server.
tunnel::Endpoint firstEndpoint(const tunnel::Relay &relay) {
    if (relay.obfuscation)
        return relay.obfuscation->endpoint;
    return relay.entry.value_or(relay.endpoint);
}

QString protocolName(tunnel::Protocol protocol) {
    switch (protocol) {
    case tunnel::Protocol::Udp:
        return u"UDP"_s;
    case tunnel::Protocol::Tcp:
        return u"TCP"_s;
    case tunnel::Protocol::Unknown:
        return {};
    }
    Q_UNREACHABLE_RETURN({});
}

template <typename Place> const Place *findByCode(const QList<Place> &places, const QString &code) {
    const auto place = std::ranges::find(places, code, &Place::code);
    return place == places.end() ? nullptr : &*place;
}

QString unknownPlace(const Catalog &catalog) {
    return catalog.text(translatable("", "Unknown"));
}

QString customListName(const QString &id, const QList<relays::CustomList> &lists,
                       const Catalog &catalog) {
    const auto list = std::ranges::find(lists, id, &relays::CustomList::id);
    return list == lists.end() ? unknownPlace(catalog) : list->name;
}

QString placeName(const relays::LocationId &location, const QList<relays::Country> &countries,
                  const Catalog &catalog) {
    const auto *country = findByCode(countries, location.country);
    if (location.city.isEmpty())
        return country ? catalog.location(country->name) : unknownPlace(catalog);
    const auto *city = country ? findByCode(country->cities, location.city) : nullptr;
    if (!city)
        return unknownPlace(catalog);
    const QString name = catalog.location(city->name);
    if (location.hostname.isEmpty())
        return name;
    return catalog.text(translatable("connect-container", "%(city)s (%(hostname)s)"),
                        {{u"city"_s, name}, {u"hostname"_s, location.hostname}});
}

// While the service has not chosen a server yet. Nothing for a choice that is not one place.
std::optional<tunnel::Location> selectedPlace(const settings::Settings &settings,
                                              const QList<relays::Country> &countries) {
    const auto *choice = std::get_if<settings::RelayChoice>(&settings.relay);
    const auto *country =
        choice && choice->location ? findByCode(countries, choice->location->country) : nullptr;
    if (!country)
        return {};
    const auto *city = findByCode(country->cities, choice->location->city);
    return tunnel::Location{.country = country->name,
                            .city = city ? city->name : QString(),
                            .hostname = city ? choice->location->hostname : QString()};
}

} // namespace

QString inAddress(const tunnel::State &state) {
    if (!hasLiveConnection(mullvadStatus(state)) || !state.relay)
        return {};
    const auto endpoint = firstEndpoint(*state.relay);
    return u"%1 %2"_s.arg(endpoint.address, protocolName(endpoint.protocol)).trimmed();
}

ConnectionDetails connectionDetails(const tunnel::State &state,
                                    const std::optional<tunnel::Location> &place) {
    ConnectionDetails details{.in = inAddress(state)};
    if (place && hasLiveConnection(mullvadStatus(state))) {
        details.outIpv4 = place->ipv4;
        details.outIpv6 = place->ipv6;
    }
    return details;
}

QString hostnameText(const QString &hostname, const QString &entryHostname,
                     const Catalog &catalog) {
    if (hostname.isEmpty() || entryHostname.isEmpty())
        return hostname;
    return catalog.text(translatable("connection-info", "%(relay)s via %(entry)s"),
                        {{u"relay"_s, hostname}, {u"entry"_s, entryHostname}});
}

QString internetLocation(const std::optional<tunnel::Location> &location, const Catalog &catalog) {
    QStringList names;
    if (location) {
        for (const auto &name : {location->country, location->city}) {
            if (!name.isEmpty())
                names << catalog.location(name);
        }
    }
    return names.join(u", ");
}

std::optional<tunnel::Location> placeAfter(const std::optional<tunnel::Location> &before,
                                           const tunnel::State &state,
                                           const settings::Settings &settings,
                                           const QList<relays::Country> &countries) {
    switch (state.phase) {
    case tunnel::Phase::Connecting:
    case tunnel::Phase::Connected:
        return state.relay && state.relay->location ? state.relay->location
                                                    : selectedPlace(settings, countries);
    case tunnel::Phase::Disconnecting:
        return state.location;
    case tunnel::Phase::Disconnected:
        return state.location ? state.location : before;
    case tunnel::Phase::Error:
    case tunnel::Phase::Unknown:
        return before;
    }
    Q_UNREACHABLE_RETURN(before);
}

QString selectedLocationName(const settings::Settings &settings,
                             const QList<relays::Country> &countries, const Catalog &catalog) {
    const auto *choice = std::get_if<settings::RelayChoice>(&settings.relay);
    if (std::holds_alternative<settings::CustomRelay>(settings.relay))
        return catalog.text(translatable("", "Custom"));
    // This version can't read what is selected.
    if (!choice)
        return unknownPlace(catalog);
    if (!choice->location)
        return catalog.text(translatable("", "Automatic"));
    if (!choice->location->customList.isEmpty())
        return customListName(choice->location->customList, settings.customLists, catalog);
    return placeName(*choice->location, countries, catalog);
}

} // namespace krtek::home
