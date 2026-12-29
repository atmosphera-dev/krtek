// SPDX-License-Identifier: GPL-3.0-or-later
// Where the connection goes, and where the user wants it to go.
#pragma once

#include "catalog.h"
#include "settings-state.h"

namespace krtek::home {

// The address that this computer talks to, as "203.0.113.14:51820 UDP". Empty without a connection.
QString inAddress(const tunnel::State &state);

// The page with the addresses. What nobody knows yet is empty.
struct ConnectionDetails {
    Q_GADGET
    Q_PROPERTY(QString in MEMBER in)
    Q_PROPERTY(QString outIpv4 MEMBER outIpv4)
    Q_PROPERTY(QString outIpv6 MEMBER outIpv6)

public:
    QString in{};
    QString outIpv4{};
    QString outIpv6{};

    bool operator==(const ConnectionDetails &) const = default;
};

ConnectionDetails connectionDetails(const tunnel::State &state,
                                    const std::optional<tunnel::Location> &place);

// "ca-van-wg-202", or "ca-van-wg-202 via se-got-wg-001".
QString hostnameText(const QString &hostname, const QString &entryHostname, const Catalog &catalog);

// Where the internet sees this computer, as "Canada, Vancouver".
QString internetLocation(const std::optional<tunnel::Location> &location, const Catalog &catalog);

// Where the internet sees this computer in a new state, or will see it once it is connected. A state
// that says nothing about it keeps the place from before.
std::optional<tunnel::Location> placeAfter(const std::optional<tunnel::Location> &before,
                                           const tunnel::State &state,
                                           const settings::Settings &settings,
                                           const QList<relays::Country> &countries);

QString selectedLocationName(const settings::Settings &settings,
                             const QList<relays::Country> &countries, const Catalog &catalog);

} // namespace krtek::home
