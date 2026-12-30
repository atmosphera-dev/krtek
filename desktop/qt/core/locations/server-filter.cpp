// SPDX-License-Identifier: GPL-3.0-or-later
#include "locations/server-filter.h"

#include "settings/settings-texts.h"

#include <QCollator>
#include <QSet>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace krtek::locations {
namespace {

const auto ownershipChip = u"ownership"_s;
const auto providersChip = u"providers"_s;

bool fits(const relays::Relay &relay, relays::Ownership ownership) {
    return ownership == relays::Ownership::Any ||
           relay.owned == (ownership == relays::Ownership::MullvadOwned);
}

QSet<QString> providerSet(const relays::RelayList &relays, relays::Ownership ownership) {
    QSet<QString> providers;
    for (const auto &country : relays.countries) {
        for (const auto &city : country.cities) {
            for (const auto &relay : city.relays) {
                if (fits(relay, ownership))
                    providers << relay.provider;
            }
        }
    }
    return providers;
}

QSet<QString> asSet(const QStringList &names) {
    return {names.begin(), names.end()};
}

// No provider in the settings means all of them.
QSet<QString> chosenProviders(const QStringList &stored, const QSet<QString> &all) {
    return stored.isEmpty() ? all : asSet(stored) & all;
}

FilterChip ownershipFilter(relays::Ownership ownership, const Catalog &catalog) {
    const auto text = ownership == relays::Ownership::MullvadOwned
                          ? catalog.text(translatable("filter-view", "Owned"))
                          : catalog.text(translatable("filter-view", "Rented"));
    return {.key = ownershipChip,
            .text = text,
            .name = text,
            .description = catalog.text(translatable("accessibility", "Clear ownership filter")),
            .canRemove = true};
}

FilterChip fixedFilter(const QString &key, const QString &text) {
    return {.key = key, .text = text, .name = text};
}

} // namespace

QStringList providersOf(const relays::RelayList &relays, relays::Ownership ownership,
                        const Catalog &catalog) {
    auto providers = providerSet(relays, ownership).values();
    std::ranges::sort(providers, QCollator(catalog.locale()));
    return providers;
}

void ServerFilter::start(const settings::RelayChoice &stored, const relays::RelayList &relays) {
    m_ownership = stored.ownership;
    m_stored = stored.providers;
    m_isChanged = false;
    setRelays(relays);
}

void ServerFilter::setRelays(const relays::RelayList &relays) {
    m_relays = relays;
    if (!m_isChanged)
        m_chosen = chosenProviders(m_stored, providerSet(relays, relays::Ownership::Any));
}

QSet<QString> ServerFilter::available() const {
    return providerSet(m_relays, m_ownership);
}

QList<ProviderRow> ServerFilter::rows(const Catalog &catalog) const {
    QList<ProviderRow> rows{{.name = catalog.text(translatable("filter-view", "All providers")),
                             .isOn = m_chosen.contains(available())}};
    for (const auto &provider : providersOf(m_relays, m_ownership, catalog))
        rows.append({.key = provider, .name = provider, .isOn = m_chosen.contains(provider)});
    return rows;
}

void ServerFilter::toggle(const QString &provider) {
    m_isChanged = true;
    if (provider.isEmpty())
        m_chosen = m_chosen.contains(available()) ? QSet<QString>() : available();
    else if (!m_chosen.remove(provider))
        m_chosen << provider;
}

bool ServerFilter::canApply() const {
    return m_chosen.intersects(available());
}

settings::RelayChoice ServerFilter::applied(settings::RelayChoice newest) const {
    newest.ownership = m_ownership;
    newest.providers.clear();
    if (!m_chosen.contains(providerSet(m_relays, relays::Ownership::Any))) {
        newest.providers = (m_chosen & available()).values();
        newest.providers.sort();
    }
    return newest;
}

QList<FilterChip> filterChips(Hop hop, const settings::Settings &settings,
                              const relays::RelayList &relays, const Catalog &catalog) {
    const auto choice = settings::relayChoiceOf(settings.relay);
    const auto filter = filterFor(hop, choice);
    QList<FilterChip> chips;
    if (filter.ownership != relays::Ownership::Any)
        chips << ownershipFilter(filter.ownership, catalog);
    const auto all = providerSet(relays, relays::Ownership::Any);
    const auto chosen = chosenProviders(filter.providers, all);
    if (chosen != all) {
        const auto count = (chosen & providerSet(relays, filter.ownership)).size();
        const auto text =
            catalog.text(translatable("select-location-view", "Providers: %(numberOfProviders)d"),
                         {{u"numberOfProviders"_s, int(count)}});
        chips << FilterChip{.key = providersChip,
                            .text = text,
                            .name = text,
                            .description = catalog.text(translatable("", "Clear")),
                            .canRemove = true};
    }
    if (!isFirst(hop, choice.multihop))
        return chips;
    if (settings.tunnelOptions.daita)
        chips << fixedFilter(u"daita"_s, catalog.text(translatable("select-location-view",
                                                                   "Setting: %(settingName)s"),
                                                      {{u"settingName"_s, settings::daitaName}}));
    const auto mode = settings.obfuscation.mode;
    if (mode == settings::ObfuscationMode::Quic || mode == settings::ObfuscationMode::Lwo)
        chips << fixedFilter(
            u"obfuscation"_s,
            catalog.text(translatable("select-location-view", "Obfuscation: %(obfuscation)s"),
                         {{u"obfuscation"_s, settings::obfuscationName(mode, catalog)}}));
    return chips;
}

settings::RelayChoice withoutFilter(settings::RelayChoice choice, Hop hop, const QString &chip) {
    const bool isEntry = hop == Hop::Entry;
    if (chip == ownershipChip)
        (isEntry ? choice.entryOwnership : choice.ownership) = relays::Ownership::Any;
    if (chip == providersChip)
        (isEntry ? choice.entryProviders : choice.providers).clear();
    return choice;
}

} // namespace krtek::locations
