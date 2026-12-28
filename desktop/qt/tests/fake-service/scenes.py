# SPDX-License-Identifier: GPL-3.0-or-later
"""The named states of the fake service.

A scene is a function that changes a service which is fresh: logged in, time left, disconnected,
nothing stored about private networks. Its name with "-" for "_" is the name of the scene. The text
below it is what `control <socket> scenes` prints.
"""
import datetime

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
    moment = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(days=days)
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
def disconnecting(service):
    """On the way out"""
    service.tunnel = new("TunnelState", {"disconnecting": {"after_disconnect": "NOTHING"}})


@scene
def locked_down(service):
    """Disconnected, and lockdown mode blocks the internet"""
    service.settings.lockdown_mode = True
    service.tunnel = service.disconnected_state()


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


@scene
def tunnel_paused(service):
    """The WireGuard tunnel waits, because the computer is in the Wi-Fi of the conditions"""
    tunnel_connected(service)
    service.wifi = WIFI
    update(service.settings.local_network_access.home_tunnels[0].conditions,
           {"enabled": True, "ssid_hex": [WIFI.hex()]})


@scene
def rules(service):
    """Local network sharing is on, with a rule for any network and one for a Wi-Fi"""
    service.wifi = WIFI
    update(service.settings.local_network_access, {"enabled": True, "rules": [
        {"id": RULE, "name": "Home", "enabled": True, "cidrs": ["192.168.1.0/24"]},
        {"id": RULE[:-1] + "2", "name": "Shed", "enabled": True, "cidrs": ["10.4.200.0/24"],
         "ssid_ids": ["U2hlZA=="]}]})


@scene
def split_dns(service):
    """Split DNS asks a server at home through the tunnel"""
    tunnel_connected(service)
    update(service.settings.local_network_access, {"split_dns": {
        "enabled": True, "suffixes": ["home.arpa"], "home_resolver": "10.8.0.1",
        "home_tunnel": {"profile_id": TUNNEL}, "path_mode": "SPLIT_DNS_PATH_MODE_TUNNEL"}})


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
def upgrade_available(service):
    """There is a newer version"""
    update(service.version_info, {"supported": True, "suggested_upgrade": {
        "version": "2027.1", "changelog": "Faster\n[linux] Better on Linux\n[macOS] Only there"}})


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
