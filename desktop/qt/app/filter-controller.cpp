// SPDX-License-Identifier: GPL-3.0-or-later
#include "filter-controller.h"

#include "settings/settings-texts.h"

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

const auto ownershipSection = u"ownership"_s;
const auto providersSection = u"providers"_s;

} // namespace

FilterController::FilterController(Session &session, const PageEntry &entry)
    : m_session(session), m_pageId(entry.id),
      m_showsOwnership(entry.openSections.value(ownershipSection, true)),
      m_showsProviders(entry.openSections.value(providersSection, true)) {
    m_filter.start(settings::relayChoiceOf(session.service.settings().relay),
                   session.service.relayList());
    connect(&session.service, &service::ServiceState::relayListChanged, this, [this] {
        m_filter.setRelays(m_session.service.relayList());
        update();
    });
    connect(&session.catalog, &Catalog::languageChanged, this, &FilterController::update);
    update();
}

void FilterController::update() {
    m_providers.setRows(m_filter.rows(m_session.catalog));
    emit changed();
}

void FilterController::setOwnership(int ownership) {
    m_filter.setOwnership(relays::Ownership(ownership));
    update();
}

void FilterController::toggle(const QString &provider) {
    m_filter.toggle(provider);
    update();
}

void FilterController::showOwnership(bool shown) {
    m_showsOwnership = shown;
    m_session.navigation.rememberSection(m_pageId, ownershipSection, shown);
    emit changed();
}

void FilterController::showProviders(bool shown) {
    m_showsProviders = shown;
    m_session.navigation.rememberSection(m_pageId, providersSection, shown);
    emit changed();
}

void FilterController::apply() {
    if (!canApply() || m_isSaving)
        return;
    m_isSaving = true;
    const auto change = [filter = m_filter](const settings::RelayChoice &newest) {
        return filter.applied(newest);
    };
    m_session.mullvadSettings.changeRelays(change).then(this, [this](bool worked) {
        m_isSaving = false;
        // The user can have gone back already, and the page is only sliding away.
        if (worked && m_session.navigation.current().id == m_pageId)
            m_session.navigation.pop();
    });
}

} // namespace krtek::app
