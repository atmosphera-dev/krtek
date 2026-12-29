// SPDX-License-Identifier: GPL-3.0-or-later
// "Filter": who owns the servers, and who runs them.
#pragma once

#include "catalog.h"
#include "locations/hop.h"

namespace krtek::locations {

// Those that have servers of this kind, sorted by name.
QStringList providersOf(const relays::RelayList &relays, relays::Ownership ownership,
                        const Catalog &catalog);

struct ProviderRow {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(bool isOn MEMBER isOn)

public:
    QString key{}; // the provider, or empty for all of them
    QString name{};
    bool isOn = false;

    bool operator==(const ProviderRow &) const = default;
};

// What the user chooses on the page, before they apply it.
class ServerFilter {
public:
    void start(const settings::RelayChoice &stored, const relays::RelayList &relays);
    // The providers are those of the settings until the user changes them.
    void setRelays(const relays::RelayList &relays);

    relays::Ownership ownership() const { return m_ownership; }
    void setOwnership(relays::Ownership ownership) { m_ownership = ownership; }

    // With "All providers" first.
    QList<ProviderRow> rows(const Catalog &catalog) const;
    void toggle(const QString &provider); // empty: all of them
    // Whether any server is left.
    bool canApply() const;
    settings::RelayChoice applied(settings::RelayChoice newest) const;

private:
    QSet<QString> available() const;

    relays::RelayList m_relays;
    relays::Ownership m_ownership = relays::Ownership::Any;
    QStringList m_stored; // the providers in the settings
    QSet<QString> m_chosen;
    bool m_isChanged = false;
};

// A filter that is in use, above the servers.
struct FilterChip {
    Q_GADGET
    Q_PROPERTY(QString key MEMBER key)
    Q_PROPERTY(QString text MEMBER text)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString description MEMBER description)
    Q_PROPERTY(bool canRemove MEMBER canRemove)

public:
    QString key{};
    QString text{};
    QString name{}; // for screen readers
    QString description{};
    bool canRemove = false;

    bool operator==(const FilterChip &) const = default;
};

QList<FilterChip> filterChips(Hop hop, const settings::Settings &settings,
                              const relays::RelayList &relays, const Catalog &catalog);
// Without one of the filters that are shown for a hop.
settings::RelayChoice withoutFilter(settings::RelayChoice choice, Hop hop, const QString &chip);

} // namespace krtek::locations
