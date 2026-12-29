# SPDX-License-Identifier: GPL-3.0-or-later
"""A small list of servers, and which of them fit to a question."""
from messages import new

# Country, city: code, name, place. Servers: number, provider, owned by Mullvad, what it can do.
# d DAITA, q QUIC, l LWO, 6 IPv6, x switched off, n not chosen for its country.
PLACES = [
    ("se", "Sweden", [
        ("got", "Gothenburg", 57.70887, 11.97456,
         [(1, "31173", True, "dql6"), (2, "31173", True, "q6"), (3, "DataPacket", False, "6")]),
        ("mma", "Malmo", 55.607075, 13.002716, [(1, "31173", True, "dl6"), (2, "Blix", False, "6")]),
        ("sto", "Stockholm", 59.3289, 18.0649, [(1, "31173", True, "x6")])]),
    ("de", "Germany", [
        ("ber", "Berlin", 52.520008, 13.404954, [(1, "DataPacket", False, "d6"), (2, "xtom", False, "")]),
        ("fra", "Frankfurt", 50.110924, 8.682127, [(1, "M247", False, "q6"), (2, "31173", True, "dql6")])]),
    ("jp", "Japan", [
        ("tyo", "Tokyo", 35.685, 139.751389, [(1, "M247", False, "6n")])]),
    ("us", "USA", [
        ("lax", "Los Angeles, CA", 34.052235, -118.243683, [(1, "Quadranet", False, "d6")]),
        ("nyc", "New York, NY", 40.73061, -73.935242, [(1, "DataPacket", False, "6"), (2, "xtom", False, "x")])]),
]


def many_places():
    """As many servers as Mullvad has: 50 countries with 3 cities of 5 servers."""
    servers = [(number, "31173", True, "dql6") for number in range(1, 6)]
    return [(f"c{country:02}", f"Country {country:02}",
             [(f"t{city}", f"Town {country:02}-{city}", country, city, servers)
              for city in range(1, 4)])
            for country in range(1, 51)]


def relay_list(places=None):
    countries, count = [], 0
    for country, country_name, cities in places or PLACES:
        converted = []
        for city, city_name, latitude, longitude, servers in cities:
            relays = []
            for number, provider, owned, abilities in servers:
                count += 1
                relay = {
                    "hostname": f"{country}-{city}-wg-{number:03}",
                    "ipv4_addr_in": f"192.0.{2 + count // 256}.{count % 256}",
                    "include_in_country": "n" not in abilities,
                    "active": "x" not in abilities,
                    "owned": owned,
                    "provider": provider,
                    "weight": 100,
                    "endpoint_data": {"public_key": "", "daita": "d" in abilities,
                                      "lwo": "l" in abilities},
                    "location": {"country": country_name, "country_code": country,
                                 "city": city_name, "city_code": city,
                                 "latitude": latitude, "longitude": longitude},
                }
                if "6" in abilities:
                    relay["ipv6_addr_in"] = f"2001:db8::{count:x}"
                if "q" in abilities:
                    relay["endpoint_data"]["quic"] = {
                        "domain": f"{relay['hostname']}.example", "token": "token",
                        "addr_in": [relay["ipv4_addr_in"]]}
                relays.append(relay)
            converted.append({"name": city_name, "code": city, "latitude": latitude,
                              "longitude": longitude, "relays": relays})
        countries.append({"name": country_name, "code": country, "cities": converted})
    return new("RelayList", {
        "countries": countries,
        "endpoint_data": {
            "port_ranges": [{"first": 53, "last": 53}, {"first": 4000, "last": 33433},
                            {"first": 51820, "last": 51820}],
            "ipv4_gateway": "10.64.0.1", "ipv6_gateway": "fc00:bbbb:bbbb:bb01::1",
            "shadowsocks_port_ranges": [{"first": 51900, "last": 51949}],
            "udp2tcp_ports": [80, 443, 5001]}})


def all_relays(relays):
    return [relay for country in relays.countries for city in country.cities
            for relay in city.relays]


def is_in(relay, constraint, custom_lists):
    """Whether a server is at the place of a LocationConstraint. An empty one means everywhere."""
    kind = constraint.WhichOneof("type")
    if kind == "location":
        places = [constraint.location]
    elif kind == "custom_list":
        lists = [each for each in custom_lists if each.id == constraint.custom_list]
        places = lists[0].locations if lists else []
    else:
        return True
    return any(
        place.country == relay.location.country_code
        and place.city in ("", relay.location.city_code)
        and place.hostname in ("", relay.hostname)
        for place in places)


def _why_not_exit(relay, general, custom_lists):
    providers = [provider.name for provider in general.providers]
    return {
        "inactive": not relay.active,
        "location": not is_in(relay, general.location, custom_lists),
        "providers": bool(providers) and relay.provider not in providers,
        "ownership": general.ownership == 1 and not relay.owned
                     or general.ownership == 2 and relay.owned,
    }


def _why_not_entry(relay, entry):
    modes = entry.obfuscation_settings.DESCRIPTOR.enum_types_by_name["SelectedObfuscation"]
    mode = modes.values_by_number[entry.obfuscation_settings.selected_obfuscation].name
    return {
        "ip_version": entry.HasField("ip_version") and entry.ip_version == 1
                      and not relay.HasField("ipv6_addr_in"),
        "daita": entry.daita_settings.enabled and not relay.endpoint_data.daita,
        "obfuscation": mode == "QUIC" and not relay.endpoint_data.HasField("quic")
                       or mode == "LWO" and not relay.endpoint_data.lwo,
    }


def partition(predicate, relays, custom_lists):
    """What the service answers to PartitionRelays. None for a question without content."""
    context = predicate.WhichOneof("context")
    if context is None:
        return None
    question = getattr(predicate, context)
    answer = new("RelayPartitions")
    fits_exit = lambda relay, general: not any(  # noqa: E731
        _why_not_exit(relay, general, custom_lists).values())
    everything = all_relays(relays)
    if context in ("entry", "exit"):
        entries = [each for each in everything
                   if fits_exit(each, question.entry.general_constraints)
                   and not any(_why_not_entry(each, question.entry).values())]
        exits = [each for each in everything if fits_exit(each, question.exit)]
        # One relay can't be both. The service looks at the entries first.
        if len(entries) == 1:
            exits = [each for each in exits if each.hostname != entries[0].hostname]
        alone = exits if context == "entry" else entries
        taken = alone[0].hostname if len(alone) == 1 else None
    for relay in everything:
        needs_other_entry = False
        if context in ("singlehop", "autohop"):
            why = _why_not_exit(relay, question.general_constraints, custom_lists)
            entry = _why_not_entry(relay, question)
            if context == "autohop" and any(entry.values()):
                needs_other_entry = True
            else:
                why.update(entry)
        elif context == "entry":
            why = _why_not_exit(relay, question.entry.general_constraints, custom_lists)
            why.update(_why_not_entry(relay, question.entry))
        else:
            why = _why_not_exit(relay, question.exit, custom_lists)
        if context in ("entry", "exit") and not any(why.values()):
            why["conflict_with_other_hop"] = relay.hostname == taken
        if any(why.values()):
            discard = answer.discards.add()
            discard.relay.hostname = relay.hostname
            for reason, applies in why.items():
                setattr(discard.why, reason, bool(applies))
        else:
            match = answer.matches.add()
            match.relay.hostname = relay.hostname
            match.metadata.needs_other_entry = needs_other_entry
            match.metadata.SetInParent()
    return answer
