// SPDX-License-Identifier: GPL-3.0-or-later
#include "relay-conversions.h"

#include "settings-conversions.h"

namespace krtek::service {
namespace {

relays::Relay readRelay(const rpc::Relay &from) {
    const auto endpoint = valueOf(from, &rpc::Relay::hasEndpointData, &rpc::Relay::endpointData);
    relays::Relay relay{
        .hostname = from.hostname(),
        .provider = from.provider(),
        .ipv4 = from.ipv4AddrIn(),
        .ipv6 = valueOf(from, &rpc::Relay::hasIpv6AddrIn, &rpc::Relay::ipv6AddrIn),
        .includeInCountry = from.includeInCountry(),
        .active = from.active(),
        .owned = from.owned(),
        .weight = from.weight().t,
        .daita = endpoint.daita(),
        .lwo = endpoint.lwo(),
    };
    if (endpoint.hasQuic()) {
        const auto &quic = endpoint.quic();
        relay.quic = {.domain = quic.domain(), .token = quic.token(), .addresses = quic.addrIn()};
    }
    return relay;
}

relays::City readCity(const rpc::RelayListCity &from) {
    relays::City city{.name = from.name(),
                      .code = from.code(),
                      .latitude = from.latitude(),
                      .longitude = from.longitude()};
    for (const auto &relay : from.relays())
        city.relays << readRelay(relay);
    return city;
}

relays::Country readCountry(const rpc::RelayListCountry &from) {
    relays::Country country{.name = from.name(), .code = from.code()};
    for (const auto &city : from.cities())
        country.cities << readCity(city);
    return country;
}

rpc::GeographicLocationConstraint writeGeographicLocation(const relays::LocationId &location) {
    rpc::GeographicLocationConstraint constraint;
    constraint.setCountry(location.country);
    if (!location.city.isEmpty())
        constraint.setCity(location.city);
    if (!location.hostname.isEmpty())
        constraint.setHostname(location.hostname);
    return constraint;
}

QList<rpc::GeographicLocationConstraint>
writeGeographicLocations(const QList<relays::LocationId> &locations) {
    QList<rpc::GeographicLocationConstraint> constraints;
    for (const auto &location : locations)
        constraints << writeGeographicLocation(location);
    return constraints;
}

selector::ExitConstraints writeExit(const relays::ExitQuery &query) {
    selector::ExitConstraints constraints;
    if (query.location)
        constraints.setLocation(writeLocation(query.location));
    QList<selector::Provider> providers;
    for (const QString &name : query.providers) {
        selector::Provider provider;
        provider.setName(name);
        providers << provider;
    }
    constraints.setProviders(providers);
    constraints.setOwnership(writeOwnership(query.ownership));
    return constraints;
}

selector::EntryConstraints writeEntry(const relays::EntryQuery &query) {
    selector::EntryConstraints constraints;
    constraints.setGeneralConstraints(writeExit(query.general));
    constraints.setObfuscationSettings(writeObfuscation(query.obfuscation));
    if (query.daita) {
        rpc::DaitaSettings daita;
        daita.setEnabled(true);
        constraints.setDaitaSettings(daita);
    }
    if (query.ipVersion)
        constraints.setIpVersion(writeIpVersion(*query.ipVersion));
    return constraints;
}

selector::MultiHopConstraints writeMultihop(const relays::Query &query) {
    selector::MultiHopConstraints constraints;
    constraints.setEntry(writeEntry(query.entry));
    constraints.setExit(writeExit(query.exit));
    return constraints;
}

relays::Discard readDiscard(const selector::DiscardedRelay &from) {
    const auto &why = from.why();
    return {
        .hostname = from.relay().hostname(),
        .inactive = why.inactive(),
        .location = why.location(),
        .providers = why.providers(),
        .ownership = why.ownership(),
        .ipVersion = why.ipVersion(),
        .daita = why.daita(),
        .obfuscation = why.obfuscation(),
        .port = why.port(),
        .conflictWithOtherHop = why.conflictWithOtherHop(),
    };
}

} // namespace

relays::RelayList readRelayList(const rpc::RelayList &from) {
    relays::RelayList list;
    for (const auto &country : from.countries())
        list.countries << readCountry(country);
    const auto endpoints =
        valueOf(from, &rpc::RelayList::hasEndpointData, &rpc::RelayList::endpointData);
    for (const auto &range : endpoints.portRanges())
        list.portRanges << relays::PortRange{.first = range.first(), .last = range.last()};
    for (const auto port : endpoints.udp2tcpPorts())
        list.udp2tcpPorts << port;
    return list;
}

relays::LocationId readGeographicLocation(const rpc::GeographicLocationConstraint &location) {
    using Location = rpc::GeographicLocationConstraint;
    return {.country = location.country(),
            .city = valueOf(location, &Location::hasCity, &Location::city),
            .hostname = valueOf(location, &Location::hasHostname, &Location::hostname)};
}

bool isKnownLocation(const rpc::LocationConstraint &constraint) {
    // Fields that the protos of this version don't have count too.
    return constraint.hasCustomList() || constraint.hasLocation() ||
           constraint == rpc::LocationConstraint();
}

relays::LocationChoice readLocation(const rpc::LocationConstraint &constraint) {
    if (constraint.hasCustomList())
        return relays::LocationId{.customList = constraint.customList()};
    if (constraint.hasLocation())
        return readGeographicLocation(constraint.location());
    return {};
}

rpc::LocationConstraint writeLocation(const relays::LocationChoice &location) {
    rpc::LocationConstraint constraint;
    if (!location)
        return constraint;
    if (location->customList.isEmpty())
        constraint.setLocation(writeGeographicLocation(*location));
    else
        constraint.setCustomList(location->customList);
    return constraint;
}

std::optional<relays::Ownership> readOwnership(rpc::Ownership ownership) {
    switch (ownership) {
    case rpc::Ownership::ANY:
        return relays::Ownership::Any;
    case rpc::Ownership::MULLVAD_OWNED:
        return relays::Ownership::MullvadOwned;
    case rpc::Ownership::RENTED:
        return relays::Ownership::Rented;
    }
    return {};
}

rpc::Ownership writeOwnership(relays::Ownership ownership) {
    switch (ownership) {
    case relays::Ownership::Any:
        return rpc::Ownership::ANY;
    case relays::Ownership::MullvadOwned:
        return rpc::Ownership::MULLVAD_OWNED;
    case relays::Ownership::Rented:
        return rpc::Ownership::RENTED;
    }
    Q_UNREACHABLE_RETURN({});
}

std::optional<relays::IpVersion> readIpVersion(rpc::IpVersion version) {
    switch (version) {
    case rpc::IpVersion::V4:
        return relays::IpVersion::V4;
    case rpc::IpVersion::V6:
        return relays::IpVersion::V6;
    }
    return {};
}

rpc::IpVersion writeIpVersion(relays::IpVersion version) {
    return version == relays::IpVersion::V6 ? rpc::IpVersion::V6 : rpc::IpVersion::V4;
}

QList<relays::CustomList> readCustomLists(const rpc::CustomListSettings &from) {
    QList<relays::CustomList> lists;
    for (const auto &each : from.customLists()) {
        relays::CustomList list{.id = each.id_proto(), .name = each.name()};
        for (const auto &location : each.locations())
            list.locations << readGeographicLocation(location);
        lists << list;
    }
    return lists;
}

rpc::CustomList writeCustomList(const relays::CustomList &from) {
    rpc::CustomList list;
    list.setId_proto(from.id);
    list.setName(from.name);
    list.setLocations(writeGeographicLocations(from.locations));
    return list;
}

rpc::NewCustomList writeNewCustomList(const relays::CustomList &from) {
    rpc::NewCustomList list;
    list.setName(from.name);
    list.setLocations(writeGeographicLocations(from.locations));
    return list;
}

selector::Predicate writeQuery(const relays::Query &query) {
    selector::Predicate predicate;
    switch (query.kind) {
    case relays::QueryKind::SingleHop:
        predicate.setSinglehop(writeEntry(query.entry));
        break;
    case relays::QueryKind::AutoHop:
        predicate.setAutohop(writeEntry(query.entry));
        break;
    case relays::QueryKind::MultihopEntry:
        predicate.setEntry(writeMultihop(query));
        break;
    case relays::QueryKind::MultihopExit:
        predicate.setExit(writeMultihop(query));
        break;
    }
    return predicate;
}

relays::Partitions readPartitions(const selector::RelayPartitions &from) {
    relays::Partitions partitions;
    for (const auto &match : from.matches()) {
        if (match.hasRelay() && match.hasMetadata())
            partitions.matches << relays::Match{.hostname = match.relay().hostname(),
                                                .needsOtherEntry =
                                                    match.metadata().needsOtherEntry()};
    }
    for (const auto &discard : from.discards()) {
        if (discard.hasRelay() && discard.hasWhy())
            partitions.discards << readDiscard(discard);
    }
    return partitions;
}

} // namespace krtek::service
