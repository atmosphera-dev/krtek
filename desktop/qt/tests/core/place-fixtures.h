// SPDX-License-Identifier: GPL-3.0-or-later
// A few places. The codes "san" and "got" are used in two countries, as the service allows.
#pragma once

#include "locations/places.h"

namespace krtek::locations::fixtures {

inline relays::Relay server(const QString &hostname,
                            const QString &provider = QStringLiteral("Own"), bool active = true) {
    return {.hostname = hostname,
            .provider = provider,
            .active = active,
            .owned = provider == QStringLiteral("Own")};
}

// Sweden: Gothenburg with 2 and 10, Malmö with one that is off. Chile and the USA: a city "san" each.
inline relays::RelayList servers() {
    using namespace Qt::StringLiterals;
    return {.countries = {
                {.name = u"USA"_s,
                 .code = u"us"_s,
                 .cities = {{.name = u"San Jose, CA"_s,
                             .code = u"san"_s,
                             .relays = {server(u"us-san-wg-001"_s, u"Rented A"_s)}}}},
                {.name = u"Sweden"_s,
                 .code = u"se"_s,
                 .cities = {{.name = u"Malmö"_s,
                             .code = u"mma"_s,
                             .relays = {server(u"se-mma-wg-001"_s, u"Own"_s, false)}},
                            {.name = u"Gothenburg"_s,
                             .code = u"got"_s,
                             .relays = {server(u"se-got-wg-10"_s), server(u"se-got-wg-2"_s)}}}},
                {.name = u"Chile"_s,
                 .code = u"cl"_s,
                 .cities = {{.name = u"Santiago"_s,
                             .code = u"san"_s,
                             .relays = {server(u"cl-san-wg-001"_s, u"Rented B"_s)}}}},
            }};
}

inline QSet<QString> allServers() {
    QSet<QString> names;
    for (const auto &country : servers().countries) {
        for (const auto &city : country.cities) {
            for (const auto &relay : city.relays)
                names << relay.hostname;
        }
    }
    return names;
}

inline QStringList names(const QList<Place> &places) {
    QStringList names;
    for (const auto &place : places)
        names << place.name;
    return names;
}

const relays::LocationId sweden{.country = QStringLiteral("se")};
const relays::LocationId gothenburg{.country = QStringLiteral("se"), .city = QStringLiteral("got")};
const relays::LocationId malmo{.country = QStringLiteral("se"), .city = QStringLiteral("mma")};
const relays::LocationId server2{.country = QStringLiteral("se"),
                                 .city = QStringLiteral("got"),
                                 .hostname = QStringLiteral("se-got-wg-2")};
const relays::LocationId server10{.country = QStringLiteral("se"),
                                  .city = QStringLiteral("got"),
                                  .hostname = QStringLiteral("se-got-wg-10")};
const relays::LocationId santiago{.country = QStringLiteral("cl"), .city = QStringLiteral("san")};
const relays::LocationId sanJose{.country = QStringLiteral("us"), .city = QStringLiteral("san")};

} // namespace krtek::locations::fixtures
