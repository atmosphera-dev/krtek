// SPDX-License-Identifier: GPL-3.0-or-later
#include "location-choice.h"

#include "locations/server-filter.h"
#include "settings/settings-texts.h"

namespace krtek::app {

using locations::Hop;
using settings::Multihop;
using settings::RelayChoice;

LocationChoice::LocationChoice(const service::ServiceState &service, MullvadSettings &settings,
                               Connection &connection, QObject *parent)
    : QObject(parent), m_service(service), m_settings(settings), m_connection(connection) {}

bool LocationChoice::hasEntry() const {
    return settings::relayChoiceOf(m_service.settings().relay).multihop == Multihop::Always;
}

void LocationChoice::showHop(Hop hop) {
    if (std::exchange(m_hop, hop) != hop)
        emit hopChanged();
}

void LocationChoice::choose(const relays::LocationId &place) {
    const auto hop = this->hop();
    const auto saved = m_settings.changeRelays(
        [hop, place](const RelayChoice &newest) { return withPlace(newest, hop, place); });
    if (hop == Hop::Entry) {
        showHop(Hop::Exit);
        return;
    }
    // Not to the place that was chosen before.
    QFuture<bool>(saved).then(this, [this](bool worked) {
        if (worked)
            m_connection.run(home::MullvadAction::Connect);
    });
}

void LocationChoice::moveTo(Hop hop, const relays::LocationId &place) {
    m_settings.changeRelays(
        [hop, place](const RelayChoice &newest) { return withPlaceOrSwapped(newest, hop, place); });
}

void LocationChoice::setMultihop(Multihop multihop) {
    m_settings.changeRelays([multihop](const RelayChoice &newest) {
        return locations::withMultihop(newest, multihop);
    });
    if (multihop != Multihop::Always)
        showHop(Hop::Exit);
}

void LocationChoice::removeFilter(const QString &chip) {
    m_settings.changeRelays([hop = hop(), chip](const RelayChoice &newest) {
        return locations::withoutFilter(newest, hop, chip);
    });
}

} // namespace krtek::app
