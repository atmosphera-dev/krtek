# SPDX-License-Identifier: GPL-3.0-or-later
"""The named states of the fake service.

A scene is a function that changes a service which is fresh: logged in, time left, disconnected,
nothing stored about private networks. Its name with "-" for "_" is the name of the scene. The text
below it is what `control <socket> scenes` prints.
"""
import datetime

import clock
import conditions
import relays
from messages import new, update

ACCOUNT = "1234123412341234"
OWN_DEVICE = "aaaaaaaa-0000-4000-8000-000000000001"
RULE = "00000000-0000-4000-8000-000000000001"
TUNNEL = "b0b28095-1f34-48e9-b432-7844a81d7ca5"
SECRET_REF = "1084667e-b00b-4dc6-918d-a30f7a8d647c"
PEER_KEY = "CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk="
WIFI = b"Burrow"

_scenes = {}


def scene(function):
    _scenes[function.__name__.replace("_", "-")] = function
    return function


def names():
    return {name: function.__doc__ for name, function in _scenes.items()}


def apply(name, service):
    _scenes[name](service)


def in_days(days):
    moment = clock.now() + datetime.timedelta(days=days)
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def device(number, name):
    return {"id": f"aaaaaaaa-0000-4000-8000-{number:012}", "name": name,
            "created": f"2026-0{number}-10T12:00:00Z"}


def base_settings():
    def method(number, name, kind):
        return {"id": {"value": f"cccccccc-0000-4000-8000-{number:012}"}, "name": name,
                "enabled": True, "access_method": {kind: {}}}
    return new("Settings", {
        "relay_settings": {"normal": {
            "location": {"location": {"country": "se"}}, "wireguard_constraints": {}}},
        "tunnel_options": {"quantum_resistant": {"state": "ON"}, "daita": {}, "enable_ipv6": True,
                           "dns_options": {"default_options": {}, "custom_options": {}}},
        "split_tunnel": {},
        "obfuscation_settings": {"udp2tcp": {}, "shadowsocks": {}, "wireguard_port": {}, "lwo": {}},
        "custom_lists": {},
        "api_access_methods": {
            "direct": method(1, "Direct", "direct"),
            "mullvad_bridges": method(2, "Mullvad Bridges", "bridges"),
            "encrypted_dns_proxy": method(3, "Encrypted DNS proxy", "encrypted_dns_proxy"),
            "domain_fronting": method(4, "Domain fronting", "domain_fronting")},
        "recents": {},
        "local_network_access": {"skip_local_rules_for_excluded_apps": True,
                                 "supports_split_dns_path_modes": True},
    })


@scene
def logged_in(_service):
    """Logged in, 30 days left, disconnected"""


@scene
def logged_out(service):
    """Nobody is logged in, the last number is remembered"""
    service.device = new("DeviceState", {"state": "LOGGED_OUT"})


@scene
def first_start(service):
    """Nobody has ever been logged in"""
    logged_out(service)
    service.history = ""


@scene
def removed_device(service):
    """This device was removed from the account"""
    service.device = new("DeviceState", {"state": "REVOKED"})


@scene
def too_many_devices(service):
    """Logged out, and the account has five devices"""
    logged_out(service)
    service.devices = [device(number, name) for number, name in enumerate(
        ("happy mole", "quick badger", "calm heron", "tidy otter", "brave newt"), 1)]


@scene
def out_of_time(service):
    """The time of the account is over"""
    service.expiry = in_days(-2)


@scene
def out_of_time_blocked(service):
    """The time of the account is over, and Mullvad blocks the internet"""
    out_of_time(service)
    service.tunnel = service.error_state({"cause": "AUTH_FAILED",
                                          "auth_failed_error": "EXPIRED_ACCOUNT"})


@scene
def removed_device_blocked(service):
    """This device was removed from the account while Mullvad blocks the internet"""
    removed_device(service)
    service.tunnel = service.error_state({"cause": "AUTH_FAILED",
                                          "auth_failed_error": "INVALID_ACCOUNT"})


@scene
def close_to_expiry(service):
    """One day and a half left"""
    service.expiry = in_days(1.5)


@scene
def connecting(service):
    """On the way to a server"""
    service.tunnel = service.connecting_state()


@scene
def connected(service):
    """Connected to a server in Sweden"""
    service.tunnel = service.connected_state()


@scene
def connected_with_features(service):
    """Connected through two servers, with many features switched on"""
    update(service.settings, {
        "allow_lan": True, "lockdown_mode": True,
        "tunnel_options": {"mtu": 1300, "daita": {"enabled": True},
                           "dns_options": {"default_options": {"block_ads": True}}},
        "relay_settings": {"normal": {"wireguard_constraints": {
            "multihop": "Always", "entry_location": {"location": {"country": "de"}}}}},
        "obfuscation_settings": {"selected_obfuscation": "QUIC"}})
    connected(service)


@scene
def multihop(service):
    """Connected with a chosen entry and exit"""
    normal = service.settings.relay_settings.normal
    normal.location.location.city = "got"
    update(normal, {"wireguard_constraints": {
        "multihop": "Always", "entry_location": {"location": {
            "country": "de", "city": "ber", "hostname": "de-ber-wg-001"}}}})
    connected(service)


@scene
def filtered(service):
    """Only servers of two providers that Mullvad rents, with DAITA"""
    normal = service.settings.relay_settings.normal
    normal.location.location.country = "de"
    update(normal, {"providers": ["DataPacket", "Quadranet"], "ownership": "RENTED",
                    "wireguard_constraints": {"multihop": "Never"}})
    service.settings.tunnel_options.daita.enabled = True


@scene
def recents(service):
    """Three places that were chosen before"""
    update(service.settings, {"recents": {"exits": [
        {"location": {"location": {"country": "se", "city": "got", "hostname": "se-got-wg-001"}}},
        {"location": {"location": {"country": "de", "city": "ber"}}},
        {"location": {"location": {"country": "jp"}}}]}})


@scene
def custom_dns(service):
    """Two DNS servers of the user's own"""
    update(service.settings.tunnel_options, {"dns_options": {
        "state": "CUSTOM", "custom_options": {"addresses": ["192.0.2.53", "9.9.9.9"]}}})


@scene
def dns_blockers(service):
    """All DNS content blockers are on"""
    update(service.settings.tunnel_options.dns_options.default_options, {
        "block_ads": True, "block_trackers": True, "block_malware": True,
        "block_adult_content": True, "block_gambling": True, "block_social_media": True})


@scene
def overrides(service):
    """Other addresses for a server"""
    update(service.settings, {"relay_overrides": [
        {"hostname": "se-got-wg-001", "ipv4_addr_in": "203.0.113.1"}]})


def connected_with(service, *features):
    connected(service)
    service.tunnel.connected.feature_indicators.Clear()
    update(service.tunnel.connected.feature_indicators, {"active_features": list(features)})


@scene
def connected_without_features(service):
    """Connected, and no feature is switched on"""
    service.settings.tunnel_options.quantum_resistant.state = 1
    connected_with(service)


@scene
def connected_with_all_features(service):
    """Connected, with everything that the app has a name for"""
    connected_with(service, *new("FeatureIndicators").DESCRIPTOR.fields_by_name[
        "active_features"].enum_type.values_by_name)


@scene
def custom_relay(service):
    """The command line has set a server of the user's own"""
    update(service.settings, {"relay_settings": {"custom": {
        "host": "vpn.example.net", "config": {
            "tunnel": {"private_key": PEER_KEY, "addresses": ["10.9.0.2"]},
            "peer": {"public_key": PEER_KEY, "allowed_ips": ["0.0.0.0/0"],
                     "endpoint": "192.0.2.90:51820"},
            "ipv4_gateway": "10.9.0.1"}}}})


@scene
def disconnecting(service):
    """On the way out"""
    service.tunnel = new("TunnelState", {"disconnecting": {"after_disconnect": "NOTHING"}})


@scene
def locked_down(service):
    """Disconnected, and lockdown mode blocks the internet"""
    service.settings.lockdown_mode = True
    service.tunnel = service.disconnected_state()


@scene
def logged_out_locked_down(service):
    """Nobody is logged in, and lockdown mode blocks the internet"""
    logged_out(service)
    locked_down(service)


@scene
def logged_out_blocked(service):
    """Nobody is logged in, and an error blocks the internet"""
    logged_out(service)
    blocked(service)


@scene
def blocked(service):
    """Connecting failed because of the firewall, the internet is blocked"""
    service.tunnel = service.error_state({"cause": "START_TUNNEL_ERROR"})


@scene
def offline(service):
    """There is no network"""
    service.tunnel = service.error_state({"cause": "IS_OFFLINE"})


@scene
def not_blocked(service):
    """Connecting failed, and the internet could not even be blocked"""
    service.tunnel = service.error_state({"cause": "SET_DNS_ERROR",
                                          "blocking_error": {"type": "GENERIC"}})


@scene
def custom_lists(service):
    """Two custom lists"""
    update(service.settings, {"custom_lists": {"custom_lists": [
        {"id": "dddddddd-0000-4000-8000-000000000001", "name": "Nordic",
         "locations": [{"country": "se", "city": "got"}, {"country": "se", "city": "mma"}]},
        {"id": "dddddddd-0000-4000-8000-000000000002", "name": "Empty"}]}})


@scene
def recents_and_lists(service):
    """Places that were chosen before for both hops, and the custom lists"""
    custom_lists(service)
    nordic = service.settings.custom_lists.custom_lists[0].id
    update(service.settings, {"recents": {
        "exits": [{"location": {"location": {"country": "de", "city": "ber"}}},
                  {"location": {"custom_list": nordic}},
                  {"location": {"location": {"country": "no"}}}],
        "entries": [{"location": {"location": {"country": "jp"}}}]}})


@scene
def many_servers(service):
    """750 servers in 50 countries, one of them chosen, without recent places"""
    service.relays = relays.relay_list(relays.many_places())
    service.settings.ClearField("recents")
    update(service.settings.relay_settings.normal, {"location": {"location": {
        "country": "c30", "city": "t2", "hostname": "c30-t2-wg-003"}}})


@scene
def api_methods(service):
    """Three ways of the user's own to reach the API"""
    def method(number, name, proxy):
        return {"id": {"value": f"eeeeeeee-0000-4000-8000-{number:012}"}, "name": name,
                "enabled": True, "access_method": {"custom": proxy}}
    update(service.settings, {"api_access_methods": {"custom": [
        method(1, "Local", {"socks5local": {
            "remote_ip": "192.0.2.80", "remote_port": 443, "remote_transport_protocol": "TCP",
            "local_port": 1080}}),
        method(2, "Remote", {"socks5remote": {
            "ip": "192.0.2.81", "port": 1080,
            "auth": {"username": "user", "password": "password"}}}),
        method(3, "Shadow", {"shadowsocks": {
            "ip": "192.0.2.82", "port": 8388, "password": "password",
            "cipher": {"name": "aes-256-gcm"}}})]}})


@scene
def tunnel_saved(service):
    """A WireGuard tunnel is stored and switched off"""
    update(service.settings.local_network_access, {"home_tunnels": [{
        "id": TUNNEL, "secret_ref": SECRET_REF, "addresses": ["10.8.0.2/32"],
        "routed_prefixes": ["10.8.0.0/24"], "peer_allowed_ips": ["10.8.0.0/24", "192.168.1.0/24"],
        "endpoint_host": "vpn.example.net", "endpoint_port": 51820, "peer_public_key": PEER_KEY,
        "persistent_keepalive": 25, "mtu": 1380, "dns_servers": ["10.8.0.1"], "conditions": {}}]})


@scene
def tunnel_connected(service):
    """The WireGuard tunnel is on and connected"""
    tunnel_saved(service)
    service.settings.local_network_access.home_tunnels[0].enabled = True


def set_conditions(service, **form):
    """In the form with groups or in the old one, which the service turns into groups."""
    stored = service.settings.local_network_access.home_tunnels[0].conditions
    stored.Clear()
    update(stored, {"enabled": True, **form})
    conditions.complete(stored)


@scene
def tunnel_paused(service):
    """The WireGuard tunnel waits, because the computer is in the Wi-Fi of the conditions"""
    tunnel_connected(service)
    service.wifi = WIFI
    set_conditions(service, groups=[{"network": "WIFI", "ssid_hex": WIFI.hex()}])


def tunnel_in_phase(service, **phase):
    tunnel_connected(service)
    service.tunnel_phase = phase


@scene
def tunnel_connecting(service):
    """The WireGuard tunnel is on its way"""
    tunnel_in_phase(service, connecting={})


@scene
def tunnel_failed(service):
    """The WireGuard tunnel is on and can't connect"""
    tunnel_in_phase(service, error="CARRIER_FAILED")


def tunnel_with_problem(problem):
    def show(service):
        """The WireGuard tunnel can't connect, and the service says why"""
        # Without an answer it still waits for the first one.
        phase = {"connecting": {}} if problem == "NO_ANSWER" else {"error": "CARRIER_FAILED"}
        tunnel_in_phase(service, problem=problem, **phase)
    show.__name__ = f"tunnel_problem_{problem.lower()}"
    return show


for each in ("KEYS_UNREADABLE", "SERVER_NOT_FOUND", "NO_NETWORK", "NO_ANSWER", "SYSTEM_REFUSED",
             "CONFIGURATION_UNUSABLE", "MULLVAD_NOT_CONNECTED"):
    scene(tunnel_with_problem(each))


@scene
def tunnel_without_keys(service):
    """The keys of the WireGuard tunnel are lost"""
    tunnel_in_phase(service, error="CREDENTIALS_UNAVAILABLE")


@scene
def tunnel_without_network(service):
    """The WireGuard tunnel waits for a network"""
    tunnel_in_phase(service, waiting_for_network={})


@scene
def tunnel_waits_for_mullvad(service):
    """The WireGuard tunnel goes through Mullvad, which is off"""
    tunnel_connected(service)
    service.settings.local_network_access.home_tunnels[0].route_through_mullvad = True


@scene
def tunnel_with_conditions(service):
    """The WireGuard tunnel is connected, and has conditions that don't apply here"""
    tunnel_connected(service)
    set_conditions(service, ssid_hex=[WIFI.hex()], cidrs=["172.16.0.0/16"])


@scene
def tunnel_paused_on_ethernet(service):
    """The WireGuard tunnel waits at home, where its ranges are reached directly"""
    tunnel_connected(service)
    tunnel = service.settings.local_network_access.home_tunnels[0]
    tunnel.routed_prefixes[:], tunnel.peer_allowed_ips[:] = ["192.168.0.0/16"], ["192.168.0.0/16"]
    set_conditions(service, groups=[{"network": "WIFI", "ssid_hex": WIFI.hex(), "cidr": "192.168.0.0/16"},
                                    {"network": "ETHERNET", "cidr": "192.168.0.0/16"}])


@scene
def tunnel_with_many_groups(service):
    """As many groups as there can be"""
    tunnel_connected(service)
    set_conditions(service, groups=[{"network": "ETHERNET", "cidr": f"10.4.{number}.0/24"}
                                    for number in range(conditions.MOST_GROUPS)])


@scene
def tunnel_replaced(service):
    """Another WireGuard tunnel than in the other scenes is stored"""
    tunnel_saved(service)
    update(service.settings.local_network_access.home_tunnels[0], {
        "id": TUNNEL[:-1] + "6", "secret_ref": SECRET_REF[:-1] + "d", "endpoint_host": "other.example.net"})


@scene
def tunnel_amnezia(service):
    """The WireGuard tunnel speaks AmneziaWG"""
    tunnel_connected(service)
    service.settings.local_network_access.home_tunnels[0].amnezia.SetInParent()


@scene
def both_connected(service):
    """Mullvad and the WireGuard tunnel are connected"""
    tunnel_connected(service)
    connected(service)


@scene
def blocked_with_tunnel(service):
    """Mullvad blocks the internet, and the WireGuard tunnel is connected"""
    tunnel_connected(service)
    blocked(service)


@scene
def connected_with_failed_tunnel(service):
    """Mullvad is connected, and the WireGuard tunnel can't connect"""
    tunnel_failed(service)
    service.tunnel = service.connected_state()


@scene
def blocked_with_failed_tunnel(service):
    """Mullvad blocks the internet, and the WireGuard tunnel can't connect"""
    tunnel_failed(service)
    blocked(service)


@scene
def logged_out_with_tunnel(service):
    """Nobody is logged in, and the WireGuard tunnel is switched off"""
    logged_out(service)
    tunnel_saved(service)


@scene
def logged_out_tunnel_connected(service):
    """Nobody is logged in, and the WireGuard tunnel is connected"""
    logged_out(service)
    tunnel_connected(service)


@scene
def rule_states(service):
    """A rule for each reason why a rule isn't used"""
    rules(service)
    policy = service.settings.local_network_access
    del policy.rules[:]
    reasons = ("NO_ELIGIBLE_NETWORK", "DIFFERENT_WIFI", "WIFI_NAME_UNKNOWN", "MULTIPLE_NETWORKS",
               "WAITING_FOR_NETWORK_DETAILS")
    update(policy, {"rules": [
        {"id": RULE, "name": "", "enabled": True,
         "cidrs": ["192.168.1.0/24", "192.168.2.0/24", "fd00:1234:5678::/48"]},
        {"id": RULE[:-1] + "2", "name": "Switched off", "cidrs": ["10.4.200.0/24"]},
        *({"id": f"{RULE[:-1]}{number}", "name": reason.replace("_", " ").capitalize(),
           "enabled": True, "cidrs": [f"10.4.{number}.0/24"], "ssid_ids": ["U2hlZA=="]}
          for number, reason in enumerate(reasons, 3))]})
    service.reasons = {f"{RULE[:-1]}{number}": reason for number, reason in enumerate(reasons, 3)}


@scene
def split_dns_needs_attention(service):
    """Split DNS has lost the rule that it used"""
    rules(service)
    update(service.settings.local_network_access, {"split_dns": {
        "enabled": True, "suffixes": ["home.arpa"], "home_resolver": "172.16.5.1",
        "local_rule_id": RULE[:-1] + "9", "path_mode": "SPLIT_DNS_PATH_MODE_LOCAL"}})


@scene
def split_dns_without_connection(service):
    """Split DNS is set up, but there is no tunnel and no rule any more"""
    update(service.settings.local_network_access, {"split_dns": {
        "enabled": True, "suffixes": ["home.arpa"], "home_resolver": "192.168.1.1",
        "local_rule_id": RULE, "path_mode": "SPLIT_DNS_PATH_MODE_LOCAL"}})


@scene
def split_dns_both_ways(service):
    """Split DNS asks a server that the tunnel and a rule reach"""
    rules(service)
    tunnel_connected(service)
    policy = service.settings.local_network_access
    policy.home_tunnels[0].routed_prefixes.append("192.168.1.0/24")
    policy.rules[0].cidrs[:] = ["10.4.1.0/24", "10.8.0.0/24"]
    update(policy, {"split_dns": {
        "enabled": True, "suffixes": ["home.arpa", "nas.lan"], "home_resolver": "10.8.0.1",
        "local_rule_id": RULE, "home_tunnel": {"profile_id": TUNNEL},
        "path_mode": "SPLIT_DNS_PATH_MODE_AUTOMATIC"}})


@scene
def long_names(service):
    """Names as long as they can be"""
    rules(service)
    tunnel_paused(service)
    service.device.device.device.name = "exceptionally verbose underground tunneling mole"
    policy = service.settings.local_network_access
    service.wifi = b"An unusually long Wi-Fi name 32b"
    tunnel = policy.home_tunnels[0]
    set_conditions(service, groups=[{"network": "WIFI", "ssid_hex": service.wifi.hex()}])
    tunnel.endpoint_host = "a-very-long-name-of-a-server.somewhere.in.the.meadow.example.net"
    tunnel.routed_prefixes[:] = ["10.8.0.0/24", "192.168.0.0/16", "172.16.0.0/12", "fd00:1234::/32"]
    policy.rules[0].name = "The rule for the printer in the workshop behind the old barn x64"
    policy.rules[1].ssid_ids[:] = [service.wifi, "Žluťoučký kůň".encode(), b"\xff\xfe\x00"]
    update(service.settings, {
        "custom_lists": {"custom_lists": [
            {"id": "dddddddd-0000-4000-8000-000000000003", "name": "A list with thirty characters.",
             "locations": [{"country": "us", "city": "lax"}]}]}})
    service.settings.relay_settings.normal.location.custom_list = \
        "dddddddd-0000-4000-8000-000000000003"


@scene
def rules(service):
    """Local network sharing is on, with a rule for any network and one for a Wi-Fi"""
    service.wifi = WIFI
    update(service.settings.local_network_access, {"enabled": True, "rules": [
        {"id": RULE, "name": "Home", "enabled": True, "cidrs": ["192.168.1.0/24"]},
        {"id": RULE[:-1] + "2", "name": "Shed", "enabled": True, "cidrs": ["10.4.200.0/24"],
         "ssid_ids": ["U2hlZA=="]}]})


def split_dns_through_tunnel(service, server):
    update(service.settings.local_network_access, {"split_dns": {
        "enabled": True, "suffixes": ["home.arpa"], "home_resolver": server,
        "home_tunnel": {"profile_id": TUNNEL}, "path_mode": "SPLIT_DNS_PATH_MODE_TUNNEL"}})


@scene
def split_dns(service):
    """Split DNS asks a server at home through the tunnel"""
    tunnel_connected(service)
    split_dns_through_tunnel(service, "10.8.0.1")


@scene
def split_dns_at_home(service):
    """WireGuard is paused, and the DNS server of this network is asked"""
    tunnel_paused_on_ethernet(service)
    split_dns_through_tunnel(service, "192.168.200.53")


@scene
def split_dns_at_home_public_dns(service):
    """WireGuard is paused, and this network hands out no private DNS server"""
    split_dns_at_home(service)
    service.network_dns = []


def split_dns_blocked_by(reason, domain=""):
    def show(service):
        """Split DNS is on, but a DNS server of this computer is blocked"""
        split_dns(service)
        service.blocked_dns = [{"address": "192.0.2.53:53", "reason": reason, "domain": domain}]
    show.__name__ = f"split_dns_blocked_{reason.lower()}"
    return show


for each in (("SAME_DOMAIN", "lab.home.arpa"), ("ONE_LABEL", "nas"), ("EARLIER_LOOKUPS",)):
    scene(split_dns_blocked_by(*each))


@scene
def unprotected(service):
    """The ranges that should be held are not"""
    tunnel_connected(service)
    service.unprotected = True


@scene
def unreadable_policy(service):
    """Settings of private networks that this app can't understand"""
    rules(service)
    service.settings.local_network_access.rules[0].cidrs[:] = ["8.8.8.0/24"]


@scene
def invalid_policy(service):
    """A stored rule that is on and has no range"""
    rules(service)
    del service.settings.local_network_access.rules[0].cidrs[:]


@scene
def rule_twice(service):
    """Two rules with one id, as after an edit of the settings file by hand"""
    rules(service)
    policy = service.settings.local_network_access
    policy.rules.add().CopyFrom(policy.rules[0])
    policy.rules[2].name = "Copy"


@scene
def damaged_tunnel(service):
    """The tunnel is on, but one of its ranges is that of a rule"""
    rules(service)
    tunnel_connected(service)
    policy = service.settings.local_network_access
    policy.home_tunnels[0].routed_prefixes.append(policy.rules[0].cidrs[0])
    service.tunnel_phase = {"inactive": {}}


@scene
def blocked_without_firewall(service):
    """Mullvad says that it blocks, but the system has refused the firewall"""
    blocked(service)
    service.mullvad_table = 0


@scene
def connected_without_firewall(service):
    """Mullvad is connected, but another program holds the firewall table"""
    connected(service)
    service.mullvad_table = 1


@scene
def upgrade_available(service):
    """There is a newer version"""
    update(service.version_info, {"supported": True, "suggested_upgrade": {
        "version": "2027.1", "changelog": "Faster\n[linux] Better on Linux\n[macOS] Only there"}})


@scene
def beta_available(service):
    """There is a newer beta version"""
    update(service.version_info, {"suggested_upgrade": {"version": "2027.1-beta1"}})


@scene
def unsupported_version(service):
    """This version is too old"""
    upgrade_available(service)
    service.version_info.supported = False


@scene
def after_upgrade(service):
    """The service is still busy with the settings of the former version"""
    logged_out(service)
    service.is_performing_post_upgrade = True


@scene
def old_service(service):
    """A service that doesn't know private networks and tools"""
    service.unknown_calls = {
        "PreviewHomeImport", "ConfirmHomeImport", "CancelHomeImport", "DeleteHomeTunnel",
        "InspectPingRoute", "RunDnsCheck", "GetHomeTunnelStatus", "GetLocalNetworkStatus",
        "SetLocalNetworkAccess"}


# Both columns of the main page at once


@scene
def out_of_time_with_tunnel(service):
    """The time of the account is over, and the WireGuard tunnel is connected"""
    tunnel_connected(service)
    out_of_time(service)


@scene
def removed_device_with_tunnel(service):
    """This device was removed from the account, and the WireGuard tunnel is connected"""
    tunnel_connected(service)
    removed_device(service)


@scene
def both_connecting(service):
    """Mullvad and the WireGuard tunnel are on their way"""
    tunnel_connecting(service)
    connecting(service)


@scene
def logged_out_locked_down_with_tunnel(service):
    """Nobody is logged in, lockdown mode is on, and the WireGuard tunnel is connected"""
    tunnel_connected(service)
    logged_out_locked_down(service)


@scene
def logged_out_locked_down_unprotected(service):
    """Nobody is logged in, lockdown mode is on, and the ranges that should be held are not"""
    unprotected(service)
    logged_out_locked_down(service)


@scene
def blocked_by_firewall(service):
    """The system refuses the rules of the firewall, the internet is blocked"""
    service.tunnel = service.error_state({"cause": "SET_FIREWALL_POLICY_ERROR",
                                          "policy_error": {"type": "GENERIC"}})
