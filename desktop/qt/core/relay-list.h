// SPDX-License-Identifier: GPL-3.0-or-later
// Mullvad's servers, and ways to name some of them.
#pragma once

#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>

#include <optional>

namespace krtek::relays {
Q_NAMESPACE

struct Quic {
    Q_GADGET
    Q_PROPERTY(QString domain MEMBER domain)
    Q_PROPERTY(QString token MEMBER token)
    Q_PROPERTY(QStringList addresses MEMBER addresses)

public:
    QString domain{};
    QString token{};
    QStringList addresses{};

    bool operator==(const Quic &) const = default;
};

struct Relay {
    Q_GADGET
    Q_PROPERTY(QString hostname MEMBER hostname)
    Q_PROPERTY(QString provider MEMBER provider)
    Q_PROPERTY(QString ipv4 MEMBER ipv4)
    Q_PROPERTY(QString ipv6 MEMBER ipv6)
    Q_PROPERTY(bool includeInCountry MEMBER includeInCountry)
    Q_PROPERTY(bool active MEMBER active)
    Q_PROPERTY(bool owned MEMBER owned)
    Q_PROPERTY(quint64 weight MEMBER weight)
    Q_PROPERTY(bool daita MEMBER daita)
    Q_PROPERTY(bool lwo MEMBER lwo)

public:
    QString hostname{};
    QString provider{};
    QString ipv4{};
    QString ipv6{}; // empty: none
    bool includeInCountry = false;
    bool active = false;
    bool owned = false;
    quint64 weight = 0;
    bool daita = false;
    bool lwo = false;
    std::optional<Quic> quic{}; // only if the server offers it

    bool operator==(const Relay &) const = default;
};

struct City {
    Q_GADGET
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString code MEMBER code)
    Q_PROPERTY(double latitude MEMBER latitude)
    Q_PROPERTY(double longitude MEMBER longitude)
    Q_PROPERTY(QList<krtek::relays::Relay> relays MEMBER relays)

public:
    QString name{};
    QString code{};
    double latitude = 0;
    double longitude = 0;
    QList<Relay> relays{};

    bool operator==(const City &) const = default;
};

struct Country {
    Q_GADGET
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString code MEMBER code)
    Q_PROPERTY(QList<krtek::relays::City> cities MEMBER cities)

public:
    QString name{};
    QString code{};
    QList<City> cities{};

    bool operator==(const Country &) const = default;
};

struct PortRange {
    Q_GADGET
    Q_PROPERTY(uint first MEMBER first)
    Q_PROPERTY(uint last MEMBER last)

public:
    uint first = 0;
    uint last = 0;

    bool operator==(const PortRange &) const = default;
};

struct RelayList {
    Q_GADGET
    Q_PROPERTY(QList<krtek::relays::Country> countries MEMBER countries)
    Q_PROPERTY(QList<krtek::relays::PortRange> portRanges MEMBER portRanges)
    Q_PROPERTY(QList<uint> udp2tcpPorts MEMBER udp2tcpPorts)

public:
    QList<Country> countries{};
    QList<PortRange> portRanges{};
    QList<uint> udp2tcpPorts{};

    bool operator==(const RelayList &) const = default;
};

// A custom list by its id, or a country, a city in it, or one server.
struct LocationId {
    Q_GADGET
    Q_PROPERTY(QString customList MEMBER customList)
    Q_PROPERTY(QString country MEMBER country)
    Q_PROPERTY(QString city MEMBER city)
    Q_PROPERTY(QString hostname MEMBER hostname)

public:
    QString customList{}; // if it is set, the others are empty
    QString country{};
    QString city{};
    QString hostname{};

    bool operator==(const LocationId &) const = default;
};

// Missing: any.
using LocationChoice = std::optional<LocationId>;

enum class Ownership { Any, MullvadOwned, Rented };
Q_ENUM_NS(Ownership)

enum class IpVersion { V4, V6 };
Q_ENUM_NS(IpVersion)

struct CustomList {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QList<krtek::relays::LocationId> locations MEMBER locations)

public:
    QString id{}; // empty for a list that doesn't exist yet
    QString name{};
    QList<LocationId> locations{}; // never other lists

    bool operator==(const CustomList &) const = default;
};

} // namespace krtek::relays
