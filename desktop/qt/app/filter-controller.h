// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "locations/server-filter.h"
#include "row-list.h"
#include "session.h"

#include <qqmlregistration.h>

namespace krtek::app {

// "Filter". Nothing is saved before the user applies it.
class FilterController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("C++ makes it")
    // The number of a `relays::Ownership`.
    Q_PROPERTY(int ownership READ ownership NOTIFY changed)
    Q_PROPERTY(krtek::RowList *providers READ providers CONSTANT)
    Q_PROPERTY(bool canApply READ canApply NOTIFY changed)
    Q_PROPERTY(bool showsOwnership READ showsOwnership NOTIFY changed)
    Q_PROPERTY(bool showsProviders READ showsProviders NOTIFY changed)

public:
    FilterController(Session &session, const PageEntry &entry);

    int ownership() const { return int(m_filter.ownership()); }
    RowList *providers() { return &m_providers; }
    bool canApply() const { return m_filter.canApply(); }
    bool showsOwnership() const { return m_showsOwnership; }
    bool showsProviders() const { return m_showsProviders; }

    Q_INVOKABLE void setOwnership(int ownership);
    Q_INVOKABLE void toggle(const QString &provider);
    Q_INVOKABLE void showOwnership(bool shown);
    Q_INVOKABLE void showProviders(bool shown);
    // Goes back once it is saved.
    Q_INVOKABLE void apply();

signals:
    void changed();

private:
    void update();

    Session &m_session;
    const quint64 m_pageId;
    locations::ServerFilter m_filter;
    RowsOf<locations::ProviderRow> m_providers;
    bool m_showsOwnership;
    bool m_showsProviders;
    bool m_isSaving = false;
};

} // namespace krtek::app
