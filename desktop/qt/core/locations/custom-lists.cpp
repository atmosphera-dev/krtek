// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/custom-lists.h"

#include <algorithm>

namespace krtek::locations {

const relays::CustomList *findList(const QList<relays::CustomList> &lists, const QString &id) {
    const auto list = std::ranges::find(lists, id, &relays::CustomList::id);
    return list == lists.end() ? nullptr : &*list;
}

relays::CustomList withPlaceAdded(relays::CustomList list, const relays::LocationId &place) {
    if (!list.locations.contains(place))
        list.locations << place;
    return list;
}

relays::CustomList withPlaceRemoved(relays::CustomList list, const relays::LocationId &place) {
    list.locations.removeAll(place);
    return list;
}

void ListName::start(const QString &stored) {
    *this = {};
    m_stored = stored;
    m_text = stored;
}

void ListName::type(const QString &text) {
    m_text = text;
    m_isTyped = true;
    m_isRefused = false;
    m_hasFailed = false;
}

bool ListName::isTaken(const QList<relays::CustomList> &lists) const {
    return std::ranges::any_of(lists, [&](const auto &list) { return list.name == name(); });
}

bool ListName::isPossible(const QList<relays::CustomList> &lists) const {
    return !m_isRefused && !name().isEmpty() && !isTaken(lists);
}

bool ListName::isWrong(const QList<relays::CustomList> &lists) const {
    return isChanged() && (m_hasFailed || !isPossible(lists));
}

bool ListName::canSave(const QList<relays::CustomList> &lists) const {
    return isChanged() && isPossible(lists);
}

QString ListName::hint(const QList<relays::CustomList> &lists, const Catalog &catalog) const {
    if (isChanged() && isTaken(lists))
        return catalog.text(translatable("custom-list-feature", "List names must be unique"));
    return isNew()
               ? catalog.text(translatable("custom-list-feature", "Enter a name for the list"))
               : catalog.text(translatable("custom-list-feature", "Enter a new name for the list"));
}

} // namespace krtek::locations
