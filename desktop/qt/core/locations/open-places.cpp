// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/open-places.h"

using namespace Qt::StringLiterals;

namespace krtek::locations {

QString keyOf(const QString &section, const relays::LocationId &id) {
    return QStringList{section, id.customList, id.country, id.city, id.hostname}.join(u'/');
}

QString sectionInside(const QString &section, const relays::LocationId &id) {
    if (!id.customList.isEmpty())
        return id.customList;
    return section == countrySection ? section : keyOf(section, id);
}

void OpenPlaces::add(States &states, const Place &place, const QString &section) const {
    const auto key = keyOf(section, place.id);
    const auto before = m_states.constFind(key);
    const bool isNew = before == m_states.constEnd() || before->given != place.isOpen;
    states.insert(key, {.given = place.isOpen, .isOpen = isNew ? place.isOpen : before->isOpen});
    for (const auto &inside : place.places)
        add(states, inside, sectionInside(section, place.id));
}

void OpenPlaces::update(const QList<Place> &countries, const QList<Place> &lists, bool isSearch) {
    States states;
    for (const auto &country : countries)
        add(states, country, countrySection);
    for (const auto &list : lists) {
        const auto key = keyOf(listSection, list.id);
        const auto before = m_states.constFind(key);
        for (const auto &inside : list.places)
            add(states, inside, sectionInside(listSection, list.id));
        // A list unfolds by itself only when it appears or something is found in it. There is nothing to see in
        // an empty one.
        const bool keeps =
            before != m_states.constEnd() && (!isSearch || before->given == list.isOpen);
        states.insert(key,
                      {.given = list.isOpen,
                       .isOpen = (keeps ? before->isOpen : list.isOpen) && !list.places.isEmpty()});
    }
    m_states = states;
}

void OpenPlaces::set(const QString &key, bool isOpen) {
    if (const auto state = m_states.find(key); state != m_states.end())
        state->isOpen = isOpen;
}

} // namespace krtek::locations
