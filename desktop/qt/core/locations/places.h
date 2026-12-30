// SPDX-License-Identifier: GPL-3.0-or-later
// The places to choose from, as a tree: countries, cities and servers, and custom lists of them.
#pragma once

#include "catalog.h"
#include "locations/hop.h"

#include <QSet>

namespace krtek::locations {

// Why a place can't be chosen. Entry and Exit: the other hop has it, and there is no second server.
enum class Off { No, Inactive, Entry, Exit };

struct Place {
    relays::LocationId id{};
    QString name{}; // in the language of the app
    Off off = Off::No;
    bool isChosen = false;
    // Whether it is unfolded, unless the user wants it otherwise: the way to the chosen place, or to what was
    // found.
    bool isOpen = false;
    QList<Place> places{};

    bool operator==(const Place &) const = default;
};

// What the user has chosen for the hop, and what the other hop has.
struct Chosen {
    relays::LocationChoice own{};
    relays::LocationChoice other{};
    Off otherReason = Off::No;
    QSet<QString> taken{}; // the servers that the other hop needs, as the service says
};
Chosen chosenPlaces(Hop hop, const settings::RelayChoice &choice);

// The name with "(Entry)" or "(Exit)" for a place that the other hop has.
QString labelOf(const Place &place, const Catalog &catalog);

QList<Place> countryPlaces(const relays::RelayList &relays, const QSet<QString> &listed,
                           const Chosen &chosen, const Catalog &catalog);

// Places that no server fits to are left out, and also those that are gone.
QList<Place> listPlaces(const QList<relays::CustomList> &lists, const QList<Place> &countries,
                        const Chosen &chosen);

// What is found, with the way to it unfolded. Everything in a place is shown if only its own name is found.
QList<Place> foundPlaces(const QList<Place> &places, const QString &text);

// Those of the last places that can still be chosen, three at most.
QList<Place> recentPlaces(const QList<relays::LocationId> &recents, const QList<Place> &countries,
                          const QList<Place> &lists);

// The names of what it is in, from the inside out: "Gothenburg, Sweden".
QString parentsText(const Place &place, const QList<Place> &countries);

int serverCount(const QList<Place> &places);

} // namespace krtek::locations
