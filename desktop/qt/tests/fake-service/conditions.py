# SPDX-License-Identifier: GPL-3.0-or-later
"""The conditions of the WireGuard tunnel, as the service reads, keeps and compares them."""
import ipaddress

ANY, ANY_WIFI, WIFI, ETHERNET = range(4)
PAUSE_ON_MATCH, CONNECT_ONLY_ON_MATCH = range(2)
MOST_GROUPS = 32


def _key(group):
    return group.network, group.ssid_hex, group.cidr


def fault(conditions):
    """Why the service refuses them, or nothing."""
    groups = conditions.groups
    if conditions.enabled and not groups:
        return "conditions need a group"
    if len(groups) > MOST_GROUPS:
        return "too many groups"
    if len({_key(group) for group in groups}) < len(groups):
        return "two groups are the same"
    for group in groups:
        if group.HasField("ssid_hex") != (group.network == WIFI):
            return "a name belongs to a Wi-Fi network"
        if group.network == ANY and not group.HasField("cidr"):
            return "any network needs a range"
        if group.HasField("cidr"):
            try:
                ipaddress.IPv4Network(group.cidr)
            except ValueError:
                return "a range is not canonical"
    return None


def _has_old_form(group):
    """Whether the old form can say exactly this."""
    return group.HasField("cidr") if group.network == ANY \
        else group.network == WIFI and not group.HasField("cidr")


def _add_old_form(conditions):
    """For clients that don't know groups. With it, the tunnel is paused at least where the groups
    pause it. So what it can't say counts on more networks, or on none if it lets the tunnel connect."""
    del conditions.ssid_hex[:], conditions.cidrs[:]
    pauses = conditions.mode == PAUSE_ON_MATCH
    for group in conditions.groups:
        if not pauses and not _has_old_form(group):
            continue
        field, value = (conditions.ssid_hex, group.ssid_hex) if group.network == WIFI \
            else (conditions.cidrs, group.cidr or "0.0.0.0/0")
        if value not in field:
            field.append(value)
    if conditions.groups and not conditions.ssid_hex and not conditions.cidrs:
        # No computer has this address. Without any entry, the old form would not be valid.
        conditions.cidrs.append("0.0.0.0/32")


def complete(conditions, saved=None):
    """What the service stores. Without groups, the old form counts if it is not the saved one."""
    if not conditions.groups:
        is_unchanged = saved is not None and saved.groups and \
            (saved.ssid_hex, saved.cidrs) == (conditions.ssid_hex, conditions.cidrs)
        if is_unchanged:
            conditions.groups.extend(saved.groups)
        for name in [] if is_unchanged else conditions.ssid_hex:
            conditions.groups.add(network=WIFI, ssid_hex=name)
        for cidr in [] if is_unchanged else conditions.cidrs:
            conditions.groups.add(cidr=cidr)
    _add_old_form(conditions)


def forget_groups(conditions):
    """As a service from before there were groups: it doesn't see them. Why it refuses the rest."""
    conditions.ClearField("groups")
    if conditions.enabled and not (conditions.ssid_hex or conditions.cidrs):
        return "conditions need a name or a range"
    return None


def _has_range(group, network):
    if not group.HasField("cidr"):
        return True
    wanted = ipaddress.ip_network(group.cidr)
    return any(ipaddress.ip_interface(address).ip in wanted for address in network["addresses"])


def _matches(group, network):
    transport = network["transport"]
    is_network = {ANY: True, ANY_WIFI: transport == "WIFI", ETHERNET: transport == "ETHERNET",
                  WIFI: "ssid_hex" in network and network["ssid_hex"] == group.ssid_hex}
    return is_network[group.network] and _has_range(group, network)


def matching(conditions, network):
    """The group that names the network best, of those that match it."""
    if not conditions.enabled:
        return None

    def closeness(group):
        prefix = ipaddress.ip_network(group.cidr).prefixlen if group.HasField("cidr") else 0
        return {ANY: 0, ANY_WIFI: 1, ETHERNET: 1, WIFI: 2}[group.network], prefix
    found = [group for group in conditions.groups if _matches(group, network)]
    return max(found, key=closeness, default=None)


def pause(group):
    """The reason, in the form that old clients know if there is one."""
    if group.network == WIFI and not group.HasField("cidr"):
        return {"matching_ssid_hex": group.ssid_hex}
    if group.network == ANY:
        return {"matching_cidr": group.cidr}
    return {"matching_group": {field.name: value for field, value in group.ListFields()}}
