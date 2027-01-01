// SPDX-License-Identifier: GPL-3.0-or-later
// The lists of places that the user makes.
#pragma once

#include "catalog.h"
#include "settings-state.h"

namespace krtek::locations {

constexpr int longestListName = 30;

const relays::CustomList *findList(const QList<relays::CustomList> &lists, const QString &id);

relays::CustomList withPlaceAdded(relays::CustomList list, const relays::LocationId &place);
relays::CustomList withPlaceRemoved(relays::CustomList list, const relays::LocationId &place);

// The name of a list while the user types it, for a new list or one that has a name.
class ListName {
public:
    void start(const QString &stored);
    void type(const QString &text);
    // The service has refused it, and would do so again.
    void refuse() { m_isRefused = true; }
    // It could not be saved now. The same one can be tried again.
    void fail() { m_hasFailed = true; }

    const QString &text() const { return m_text; }
    // As it is saved.
    QString name() const { return m_text.trimmed(); }
    bool isNew() const { return m_stored.isEmpty(); }
    bool isChanged() const { return m_isTyped && (isNew() || name() != m_stored); }
    bool isWrong(const QList<relays::CustomList> &lists) const;
    bool canSave(const QList<relays::CustomList> &lists) const;
    // What to enter, or what is wrong with it.
    QString hint(const QList<relays::CustomList> &lists, const Catalog &catalog) const;

private:
    bool isTaken(const QList<relays::CustomList> &lists) const;
    bool isPossible(const QList<relays::CustomList> &lists) const;

    QString m_stored;
    QString m_text;
    bool m_isTyped = false;
    bool m_isRefused = false;
    bool m_hasFailed = false;
};

} // namespace krtek::locations
