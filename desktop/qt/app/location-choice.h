// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "connection.h"
#include "locations/scroll-memory.h"
#include "mullvad-settings.h"

namespace krtek::app {

// What the user chooses about the servers, and which hop they look at. It lasts as long as the app runs.
class LocationChoice : public QObject {
    Q_OBJECT

public:
    LocationChoice(const service::ServiceState &service, MullvadSettings &settings,
                   Connection &connection, QObject *parent = nullptr);

    // Only with two servers all the time there is an entry to choose.
    bool hasEntry() const;
    locations::Hop hop() const { return hasEntry() ? m_hop : locations::Hop::Exit; }
    void showHop(locations::Hop hop);

    // For the hop that is shown. An exit is what the user wants to be connected to, so it connects.
    void choose(const relays::LocationId &place);
    void moveTo(locations::Hop hop, const relays::LocationId &place);
    void setMultihop(settings::Multihop multihop);
    void removeFilter(const QString &chip);

    // Where the page was scrolled to, for when the user comes back to it.
    struct LeftAt {
        quint64 page = 0;
        locations::ListPosition position{};
    };
    LeftAt leftAt{};

signals:
    void hopChanged();

private:
    const service::ServiceState &m_service;
    MullvadSettings &m_settings;
    Connection &m_connection;
    locations::Hop m_hop = locations::Hop::Exit;
};

} // namespace krtek::app
