// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/places.h"

#include <QHash>

namespace krtek::locations {

// Which places are unfolded. Each starts as `Place::isOpen` says, and the user can change it. What they chose
// stays until there is a new reason: another place was chosen, or something was found in it.
class OpenPlaces {
public:
    // The places that are listed now, under a name for their section. The others are forgotten.
    // `isSearch`: the text of a search is typed.
    void update(const QList<Place> &countries, const QList<Place> &lists, bool isSearch);
    void set(const QString &key, bool isOpen);
    bool isOpen(const QString &key) const { return m_states.value(key).isOpen; }
    void clear() { m_states.clear(); }

private:
    struct State {
        bool given = false;
        bool isOpen = false;
    };
    using States = QHash<QString, State>;
    void add(States &states, const Place &place, const QString &section) const;

    States m_states;
};

// Which row it is, for a place in a section: the countries, the recent ones, or one of the lists.
QString keyOf(const QString &section, const relays::LocationId &id);

// The section for what is inside of a place. A list can have a city and a server of it, and then that server has
// two rows.
QString sectionInside(const QString &section, const relays::LocationId &id);

inline const QString countrySection = QStringLiteral("all");
inline const QString recentSection = QStringLiteral("recent");
inline const QString listSection = QStringLiteral("lists");

} // namespace krtek::locations
