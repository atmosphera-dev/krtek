# SPDX-License-Identifier: GPL-3.0-or-later
"""What the fake service knows and how it answers. Methods with the name of a call answer it."""
import asyncio
import ipaddress
import re
import uuid
from pathlib import Path

import grpc

import clock
import conditions
import relays
import scenes
import wireguard
from messages import new, update

Code = grpc.StatusCode
VERSION_FILE = Path(__file__).resolve().parents[4] / "dist-assets/desktop-product-version.txt"
SPLIT_DNS_LOCAL, SPLIT_DNS_TUNNEL, SPLIT_DNS_AUTOMATIC = range(3)
LOCAL_RANGES = [ipaddress.ip_network(text) for text in (
    "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "fc00::/7", "fe80::/10")]


class Refusal(Exception):
    """The error that a call ends with."""

    def __init__(self, code, message="", details=b""):
        super().__init__(message)
        self.code, self.message, self.details = code, message, details


def rule_fault(rules, index):
    rule = rules[index]
    if index >= 64:
        return "too many local rules"
    if any(other.id == rule.id for other in rules[:index]):
        return "duplicate local rule identifier"
    if len(rule.name) > 64 or len(rule.cidrs) > 32 or len(rule.ssid_ids) > 16:
        return "a rule is too long"
    if rule.enabled and not rule.cidrs:
        return "a rule needs a range"
    return None


def policy_problem(policy, saved):
    """What is damaged already can stay as it is or be turned off, but only that."""
    if len(policy.home_tunnels) > max(1, len(saved.home_tunnels)):
        return "too many Home records"
    damaged = [rule for index, rule in enumerate(saved.rules) if rule_fault(saved.rules, index)]
    for index, rule in enumerate(policy.rules):
        fault = rule_fault(policy.rules, index)
        old = next((old for old in damaged if rule in (old, _turned_off(old))), None)
        if fault and old is None:
            return fault
        if fault:
            damaged.remove(old)
        if rule in saved.rules:
            continue
        for cidr in rule.cidrs:
            network = ipaddress.ip_network(cidr)
            if not any(network.version == scope.version and network.subnet_of(scope)
                       for scope in LOCAL_RANGES):
                return "a range is not local"
    return None


def _turned_off(rule):
    copy = type(rule)()
    copy.CopyFrom(rule)
    copy.enabled = False
    return copy


def comparable(policy):
    """As the service compares: by meaning, without what it doesn't know."""
    copy = type(policy)()
    copy.CopyFrom(policy)
    copy.DiscardUnknownFields()
    copy.supports_split_dns_path_modes = False
    if not copy.HasField("skip_local_rules_for_excluded_apps"):
        copy.skip_local_rules_for_excluded_apps = True
    if copy.split_dns == type(copy.split_dns)():
        copy.ClearField("split_dns")
    return copy


class Service:
    def __init__(self, version=None):
        self.version = version or VERSION_FILE.read_text().strip()
        self.listeners, self.upgrade_listeners = set(), set()
        self.revision = 0
        # Where connecting stops: "connected", or "connecting" to look at that state.
        self.connect_until = "connected"
        self.show("logged-in")

    # What it knows

    def show(self, name):
        """Starts over with a scene. The revisions go on, as in a service that keeps running."""
        self.settings = scenes.base_settings()
        self.device = new("DeviceState", {"state": "LOGGED_IN", "device": {
            "account_number": scenes.ACCOUNT, "device": scenes.device(1, "happy mole")}})
        self.devices = [scenes.device(1, "happy mole"), scenes.device(2, "quick badger")]
        self.history = scenes.ACCOUNT
        self.expiry = scenes.in_days(30)
        self.vouchers = {"AAAABBBBCCCCDDDD": 30 * 86400}
        self.used_vouchers = {"USEDUSEDUSEDUSED"}
        self.relays = relays.relay_list()
        self.version_info = new("AppVersionInfo", {"supported": True})
        self.is_performing_post_upgrade = False
        self.unknown_calls = set()
        self._knows_groups = True
        self.wifi, self.unprotected = None, False
        # Why Mullvad's firewall table isn't there, although it should be.
        self.mullvad_table = None
        # Servers that systemd-resolved may not ask, while split DNS is on.
        self.blocked_dns = []
        # The private DNS servers that this network hands out.
        self.network_dns = ["192.168.1.1"]
        # What the tunnel does, if it isn't what follows from the settings.
        self.tunnel_phase = None
        # Why rules aren't used, by their id, if that isn't what follows either.
        self.reasons = {}
        self.working_proxies = True
        self.draft = None
        self.current_method = self.settings.api_access_methods.direct
        self.tunnel = self.disconnected_state()
        scenes.apply(name, self)
        self.revision += 1

    @property
    def knows_groups(self):
        """Without them it is a service from before there were groups of conditions."""
        return self._knows_groups

    @knows_groups.setter
    def knows_groups(self, value):
        self._knows_groups = value
        if not value:
            for tunnel in self.policy.home_tunnels:
                tunnel.conditions.ClearField("groups")

    def everything(self):
        """The events that tell a client all of it."""
        return [{"tunnel_state": self.tunnel}, {"settings": self.settings},
                {"device": self._device_event("UPDATED" if self.is_logged_in else "LOGGED_OUT")},
                {"relay_list": self.relays}, {"version_info": self.version_info},
                {"new_access_method": self.current_method}, *self._status_events()]

    @property
    def is_logged_in(self):
        return self.device.state == 0

    def publish(self, events):
        for event in events:
            message = new("DaemonEvent")
            for name, value in event.items():
                getattr(message, name).CopyFrom(value)
            self.send(message)

    def send(self, message):
        for queue in self.listeners:
            queue.put_nowait(message)

    def _settings_changed(self):
        self.publish([{"settings": self.settings}])
        phase = self.tunnel.WhichOneof("state")
        if phase == "connected":
            self._set_tunnel(self.connected_state())
        elif phase == "disconnected":
            self._set_tunnel(self.disconnected_state())

    def _device_event(self, cause):
        event = new("DeviceEvent", {"cause": cause})
        event.new_state.CopyFrom(self.device)
        return event

    # The tunnel to Mullvad

    def _set_tunnel(self, state):
        if state != self.tunnel:
            self.tunnel = state
            self.publish([{"tunnel_state": state}])
            self._networks_changed()

    def disconnected_state(self):
        return new("TunnelState", {"disconnected": {
            "disconnected_location": {"ipv4": "198.51.100.7", "country": "Sweden",
                                      "city": "Malmo", "latitude": 55.6, "longitude": 13.0},
            "locked_down": self.settings.lockdown_mode}})

    @staticmethod
    def error_state(error):
        return new("TunnelState", {"error": {"error_state": error}})

    def _route(self):
        """The server, its entry, and the features, as the settings want them."""
        normal = self.settings.relay_settings.normal
        lists = self.settings.custom_lists.custom_lists
        usable = [relay for relay in relays.all_relays(self.relays) if relay.active]
        find = lambda place: next(  # noqa: E731
            (relay for relay in usable if relays.is_in(relay, place, lists)), None)
        wireguard_constraints = normal.wireguard_constraints
        is_multihop = wireguard_constraints.multihop == 1
        return find(normal.location), \
            find(wireguard_constraints.entry_location) if is_multihop else None

    def _features(self, has_entry):
        options, blockers = self.settings.tunnel_options, self.settings.tunnel_options.dns_options
        mode = self.settings.obfuscation_settings.selected_obfuscation
        modes = {2: "WIREGUARD_PORT", 3: "UDP_2_TCP", 4: "SHADOWSOCKS", 5: "QUIC", 6: "LWO"}
        features = {
            "QUANTUM_RESISTANCE": options.quantum_resistant.state == 0,
            "MULTIHOP": has_entry,
            "LOCKDOWN_MODE": self.settings.lockdown_mode,
            modes.get(mode, ""): mode in modes,
            "LAN_SHARING": self.settings.allow_lan,
            "DNS_CONTENT_BLOCKERS": blockers.state == 0
                                    and bool(blockers.default_options.ListFields()),
            "CUSTOM_DNS": blockers.state == 1,
            "SERVER_IP_OVERRIDE": bool(self.settings.relay_overrides),
            "CUSTOM_MTU": options.HasField("mtu"),
            "DAITA": options.daita.enabled,
        }
        return {"active_features": [name for name, is_on in features.items() if is_on]}

    def _tunnel_values(self):
        relay, entry = self._route()
        if relay is None:
            return None
        options = self.settings.tunnel_options
        endpoint = {"address": f"{relay.ipv4_addr_in}:51820", "protocol": "UDP",
                    "quantum_resistant": options.quantum_resistant.state == 0,
                    "tunnel_metadata": {"tunnel_interface": "wg0-mullvad"},
                    "daita": options.daita.enabled}
        location = {"ipv4": relay.ipv4_addr_in, "country": relay.location.country,
                    "city": relay.location.city, "latitude": relay.location.latitude,
                    "longitude": relay.location.longitude, "mullvad_exit_ip": True,
                    "hostname": relay.hostname}
        if entry is not None:
            endpoint["entry_endpoint"] = {"address": f"{entry.ipv4_addr_in}:51820"}
            location["entry_hostname"] = entry.hostname
        if self.settings.obfuscation_settings.selected_obfuscation == 5:
            endpoint["obfuscation"] = {"single": {
                "endpoint": {"address": f"{(entry or relay).ipv4_addr_in}:443"},
                "obfuscation_type": "QUIC"}}
        return {"relay_info": {"tunnel_endpoint": endpoint, "location": location},
                "feature_indicators": self._features(entry is not None)}

    def _on_the_way(self, phase):
        values = self._tunnel_values()
        if values is None:
            return self.error_state({"cause": "TUNNEL_PARAMETER_ERROR",
                                     "parameter_error": "NO_MATCHING_RELAY"})
        return new("TunnelState", {phase: values})

    def connecting_state(self):
        return self._on_the_way("connecting")

    def connected_state(self):
        return self._on_the_way("connected")

    def ConnectTunnel(self, _request):
        if not self.is_logged_in:
            return new("BoolValue", False)
        self._set_tunnel(self.connecting_state())
        if self.tunnel.HasField("connecting") and self.connect_until == "connected":
            self._set_tunnel(self.connected_state())
        return new("BoolValue", True)

    def DisconnectTunnel(self, _request):
        was_on = not self.tunnel.HasField("disconnected")
        if was_on:
            self._set_tunnel(new("TunnelState", {"disconnecting": {"after_disconnect": "NOTHING"}}))
            self._set_tunnel(self.disconnected_state())
        return new("BoolValue", was_on)

    def ReconnectTunnel(self, request):
        if self.tunnel.HasField("disconnected"):
            return new("BoolValue", False)
        self._set_tunnel(new("TunnelState", {"disconnecting": {"after_disconnect": "RECONNECT"}}))
        return self.ConnectTunnel(request)

    def GetTunnelState(self, _request):
        return self.tunnel

    # Account and devices

    def _log_out(self, state, cause):
        self.device = new("DeviceState", {"state": state})
        self.publish([{"device": self._device_event(cause)}])
        self.DisconnectTunnel(None)

    def CreateNewAccount(self, _request):
        if self.is_logged_in:
            raise Refusal(Code.ALREADY_EXISTS, "Already logged in")
        # Without any time, so it ended when the account was made.
        self.expiry = scenes.in_days(-0.001)
        self._log_in("4321432143214321")
        return new("StringValue", "4321432143214321")

    def _log_in(self, number):
        self.history = number
        self.device = new("DeviceState", {"state": "LOGGED_IN", "device": {
            "account_number": number, "device": self.devices[0]}})
        self.publish([{"device": self._device_event("LOGGED_IN")}])

    def LoginAccount(self, request):
        if self.is_logged_in:
            raise Refusal(Code.ALREADY_EXISTS, "Already logged in")
        if request.value != scenes.ACCOUNT:
            raise Refusal(Code.UNAUTHENTICATED, "The account does not exist")
        if len(self.devices) >= 5:
            raise Refusal(Code.RESOURCE_EXHAUSTED, "There are too many devices")
        self._log_in(request.value)

    def LogoutAccount(self, _request):
        self._log_out("LOGGED_OUT", "LOGGED_OUT")

    def DeleteAccount(self, request):
        if not self.is_logged_in:
            raise Refusal(Code.UNAUTHENTICATED, "No account number")
        if request.value != self.device.device.account_number:
            raise Refusal(Code.INVALID_ARGUMENT, "Another account is logged in")
        self.history = ""
        self._log_out("LOGGED_OUT", "LOGGED_OUT")

    def GetAccountData(self, request):
        if request.value not in (scenes.ACCOUNT, "4321432143214321"):
            raise Refusal(Code.UNAUTHENTICATED, "The account does not exist")
        return new("AccountData", {"id": "account", "expiry": self.expiry})

    def GetAccountHistory(self, _request):
        return new("AccountHistory", {"number": self.history} if self.history else {})

    def ClearAccountHistory(self, _request):
        self.history = ""

    def GetWwwAuthToken(self, _request):
        return new("StringValue", "token")

    def SubmitVoucher(self, request):
        code = request.value.replace("-", "")
        if code in self.used_vouchers:
            raise Refusal(Code.RESOURCE_EXHAUSTED, "This voucher code has already been used")
        if code not in self.vouchers:
            raise Refusal(Code.NOT_FOUND, "This voucher code is invalid")
        self.used_vouchers.add(code)
        self.expiry = scenes.in_days(60)
        return new("VoucherSubmission",
                   {"seconds_added": self.vouchers.pop(code), "new_expiry": self.expiry})

    def GetDevice(self, _request):
        return self.device

    def UpdateDevice(self, _request):
        pass

    def ListDevices(self, request):
        if request.value != scenes.ACCOUNT:
            raise Refusal(Code.UNAUTHENTICATED, "The account does not exist")
        return new("DeviceList", {"devices": self.devices})

    def RemoveDevice(self, request):
        left = [each for each in self.devices if each["id"] != request.device_id]
        if len(left) == len(self.devices):
            raise Refusal(Code.NOT_FOUND, "The device does not exist")
        self.devices = left
        self.publish([{"remove_device": new("RemoveDeviceEvent", {
            "account_number": request.account_number, "new_device_list": left})}])
        if self.is_logged_in and request.device_id == self.device.device.device.id:
            self._log_out("REVOKED", "REVOKED")

    # Settings

    def GetSettings(self, _request):
        return self.settings

    def _set(self, name, value):
        setattr(self.settings, name, value)
        self._settings_changed()

    def _copy(self, target, value):
        target.CopyFrom(value)
        self._settings_changed()

    def SetAllowLan(self, request):
        self._set("allow_lan", request.value)

    def SetShowBetaReleases(self, request):
        self._set("show_beta_releases", request.value)

    def SetLockdownMode(self, request):
        self._set("lockdown_mode", request.value)

    def SetAutoConnect(self, request):
        self._set("auto_connect", request.value)

    def SetEnableIpv6(self, request):
        self.settings.tunnel_options.enable_ipv6 = request.value
        self._settings_changed()

    def SetEnableDaita(self, request):
        self.settings.tunnel_options.daita.enabled = request.value
        self._settings_changed()

    def SetQuantumResistantTunnel(self, request):
        self._copy(self.settings.tunnel_options.quantum_resistant, request)

    def SetWireguardMtu(self, request):
        self.settings.tunnel_options.ClearField("mtu")
        if request.value:
            self.settings.tunnel_options.mtu = request.value
        self._settings_changed()

    def SetDnsOptions(self, request):
        self._copy(self.settings.tunnel_options.dns_options, request)

    def SetRelaySettings(self, request):
        if request.WhichOneof("endpoint") is None:
            raise Refusal(Code.INVALID_ARGUMENT, "missing endpoint")
        self._copy(self.settings.relay_settings, request)

    def SetObfuscationSettings(self, request):
        self._copy(self.settings.obfuscation_settings, request)

    def SetEnableRecents(self, request):
        self.settings.ClearField("recents")
        if request.value:
            self.settings.recents.SetInParent()
        self._settings_changed()

    def ApplyJsonSettings(self, request):
        if not request.value.lstrip().startswith("{"):
            raise Refusal(Code.INVALID_ARGUMENT, "Failed to parse the settings")
        update(self.settings, {"relay_overrides": [
            {"hostname": "se-got-wg-001", "ipv4_addr_in": "203.0.113.1"}]})
        self._settings_changed()

    def ClearAllRelayOverrides(self, _request):
        self.settings.ClearField("relay_overrides")
        self._settings_changed()

    def GetMigrationEvent(self, _request):
        return new("SplitFilterMigration")

    def ClearMigrationMessage(self, _request):
        pass

    # Servers and lists

    def GetRelayLocations(self, _request):
        return self.relays

    def PartitionRelays(self, request):
        answer = relays.partition(request, self.relays, self.settings.custom_lists.custom_lists)
        if answer is None:
            raise Refusal(Code.INVALID_ARGUMENT, "missing context")
        return answer

    def _check_list_name(self, name, own_id=None):
        lists = self.settings.custom_lists.custom_lists
        if len(name) > 30:
            raise Refusal(Code.INVALID_ARGUMENT, "Custom list name too long",
                          b"custom_list_list_name_too_long")
        if any(each.name == name and each.id != own_id for each in lists):
            raise Refusal(Code.ALREADY_EXISTS, "Custom list with name already exists",
                          b"custom_list_list_exists")

    def _find_list(self, list_id):
        for each in self.settings.custom_lists.custom_lists:
            if each.id == list_id:
                return each
        raise Refusal(Code.NOT_FOUND, "Custom list not found")

    def CreateCustomList(self, request):
        self._check_list_name(request.name)
        added = self.settings.custom_lists.custom_lists.add(id=str(uuid.uuid4()), name=request.name)
        added.locations.extend(request.locations)
        self._settings_changed()
        return new("StringValue", added.id)

    def UpdateCustomList(self, request):
        stored = self._find_list(request.id)
        self._check_list_name(request.name, request.id)
        self._copy(stored, request)

    def DeleteCustomList(self, request):
        self.settings.custom_lists.custom_lists.remove(self._find_list(request.value))
        self._settings_changed()

    # Ways to reach the API

    def _methods(self):
        methods = self.settings.api_access_methods
        return [methods.direct, methods.mullvad_bridges, methods.encrypted_dns_proxy,
                methods.domain_fronting, *methods.custom]

    def _find_method(self, method_id):
        for each in self._methods():
            if each.id.value == method_id.value:
                return each
        raise Refusal(Code.UNKNOWN, "Cannot find method")

    def _check_method_name(self, name, own_id=None):
        """As the service does it, which doesn't compare with the built-in methods."""
        custom = self.settings.api_access_methods.custom
        if any(each.name == name and each.id.value != own_id for each in custom):
            raise Refusal(Code.ALREADY_EXISTS, "Access method with name already exists",
                          b"api_access_method_exists")

    def AddApiAccessMethod(self, request):
        self._check_method_name(request.name)
        added = self.settings.api_access_methods.custom.add(name=request.name,
                                                            enabled=request.enabled)
        added.id.value = str(uuid.uuid4())
        added.access_method.CopyFrom(request.access_method)
        self._settings_changed()
        return added.id

    def UpdateApiAccessMethod(self, request):
        stored = self._find_method(request.id)
        self._check_method_name(request.name, request.id.value)
        self._copy(stored, request)

    def RemoveApiAccessMethod(self, request):
        custom = self.settings.api_access_methods.custom
        method = self._find_method(request)
        if method not in list(custom):
            raise Refusal(Code.UNKNOWN, "Cannot remove built-in access method")
        custom.remove(method)
        self._settings_changed()

    def SetApiAccessMethod(self, request):
        self.current_method = self._find_method(request)
        self.publish([{"new_access_method": self.current_method}])

    def GetCurrentApiAccessMethod(self, _request):
        return self.current_method

    def TestApiAccessMethodById(self, request):
        self._find_method(request)
        return new("BoolValue", self.working_proxies)

    def TestCustomApiAccessMethod(self, _request):
        return new("BoolValue", self.working_proxies)

    def ShadowsocksCiphers(self, _request):
        return new("Shadowsocks.Ciphers", {"ciphers": [
            {"name": "aes-256-gcm"}, {"name": "chacha20-ietf-poly1305"}]})

    # Split tunneling, versions

    def SplitTunnelIsSupported(self, _request):
        return new("BoolValue", True)

    def NeedFullDiskPermissions(self, _request):
        return new("BoolValue", False)

    def CheckVolumes(self, _request):
        pass

    def AddSplitTunnelApp(self, request):
        self.settings.split_tunnel.apps.append(request.value)
        self._settings_changed()

    def RemoveSplitTunnelApp(self, request):
        apps = self.settings.split_tunnel.apps
        if request.value in apps:
            apps.remove(request.value)
        self._settings_changed()

    def SetSplitTunnelState(self, request):
        self.settings.split_tunnel.enable_exclusions = request.value
        self._settings_changed()

    def GetCurrentVersion(self, _request):
        return new("StringValue", self.version)

    def GetVersionInfo(self, _request):
        return self.version_info

    def IsPerformingPostUpgrade(self, _request):
        return new("BoolValue", self.is_performing_post_upgrade)

    def PrepareRestartV2(self, _request):
        pass

    def AppUpgrade(self, _request):
        for queue in self.upgrade_listeners:
            queue.put_nowait(new("AppUpgradeEvent", {"download_starting": {}}))

    def AppUpgradeAbort(self, _request):
        for queue in self.upgrade_listeners:
            queue.put_nowait(new("AppUpgradeEvent", {"upgrade_aborted": {}}))

    def GetAppUpgradeCacheDir(self, _request):
        return new("StringValue", "/var/cache/krtek/mullvad-update")

    # Private networks

    @property
    def policy(self):
        return self.settings.local_network_access

    def _networks_changed(self):
        self.revision += 1
        self.publish(self._status_events())

    def _status_events(self):
        return [{"home_tunnel_status": self.GetHomeTunnelStatus(None)},
                {"local_network_status": self.GetLocalNetworkStatus(None)}]

    def _network(self):
        network = {"transport": "ETHERNET", "addresses": ["192.168.1.7/24"]}
        return network if self.wifi is None else {**network, "transport": "WIFI",
                                                  "ssid_hex": self.wifi.hex()}

    def _tunnel_phase(self):
        tunnel = self.policy.home_tunnels[0] if self.policy.home_tunnels else None
        if tunnel is None or not tunnel.enabled:
            return {"inactive": {}}
        if self.tunnel_phase is not None:
            return self.tunnel_phase
        group = conditions.matching(tunnel.conditions, self._network())
        if group is not None and tunnel.conditions.mode == 0:
            return {"paused_by_condition": conditions.pause(group)}
        if group is None and tunnel.conditions.enabled and tunnel.conditions.mode == 1:
            return {"paused_by_condition": {"no_match": {}}}
        if tunnel.route_through_mullvad and not self.tunnel.HasField("connected"):
            return {"error": "WAITING_FOR_MULLVAD"}
        return {"last_handshake_unix_seconds": int(clock.now().timestamp())}

    def GetHomeTunnelStatus(self, _request):
        return new("HomeTunnelStatus", {"revision": self.revision, "network": self._network(),
                                        **self._tunnel_phase()})

    def _ranges_are_direct(self):
        """At home, whether the tunnel is on or off."""
        return any(tunnel.conditions.mode == 0 and
                   conditions.matching(tunnel.conditions, self._network()) is not None
                   for tunnel in self.policy.home_tunnels)

    def _split_dns_answers(self):
        """Who is asked for the names of split DNS: the way and the servers, or nothing if it is off."""
        split_dns = self.policy.split_dns
        if not split_dns.enabled:
            return None
        mode = split_dns.path_mode
        rule = next((rule for rule in self.policy.rules if rule.id == split_dns.local_rule_id), None)
        uses_rule = mode in (SPLIT_DNS_AUTOMATIC, SPLIT_DNS_LOCAL) and rule is not None
        if uses_rule and self._rule_status(rule)["state"] == "FORWARDING":
            return {"way": "LOCAL_RULE", "servers": [split_dns.home_resolver]}
        if mode not in (SPLIT_DNS_AUTOMATIC, SPLIT_DNS_TUNNEL):
            return {"way": "NOBODY"}
        if self._ranges_are_direct():
            return {"way": "THIS_NETWORK", "servers": self.network_dns} if self.network_dns \
                else {"way": "LIKE_OTHER_NAMES"}
        if not any(tunnel.enabled for tunnel in self.policy.home_tunnels):
            return {"way": "NOBODY"}
        return {"way": "WIREGUARD", "servers": [split_dns.home_resolver]}

    def _rule_status(self, rule):
        reason = None
        if rule.id in self.reasons:
            reason = self.reasons[rule.id]
        elif not self.policy.enabled:
            reason = "POLICY_OFF"
        elif not rule.enabled:
            reason = "RULE_OFF"
        elif rule.ssid_ids and self.wifi is None:
            reason = "WIFI_NAME_UNKNOWN"
        elif rule.ssid_ids and self.wifi not in rule.ssid_ids:
            reason = "DIFFERENT_WIFI"
        return {"id": rule.id, "state": "FORWARDING"} if reason is None else \
            {"id": rule.id, "state": "INACTIVE", "reason": reason}

    def GetLocalNetworkStatus(self, _request):
        rules = [self._rule_status(rule) for rule in self.policy.rules]
        is_open = any(rule["state"] == "FORWARDING" for rule in rules)
        status = new("LocalNetworkStatus", {
            "revision": self.revision, "observer_available": True,
            "forwarding": "ACTIVE" if is_open else "OFF", "rules": rules,
            "current_wifi": {}, "local_guard": "LOCAL_GUARD_SYSTEM" if is_open
                                               else "LOCAL_GUARD_CLOSED",
            "blocked_dns": self.blocked_dns, "ranges_direct": self._ranges_are_direct(),
            "split_dns": "SPLIT_DNS_ACTIVE" if self.policy.split_dns.enabled else "SPLIT_DNS_OFF"})
        answers = self._split_dns_answers()
        if answers is not None:
            update(status, {"split_dns_answers": answers})
        if self.wifi is None:
            status.current_wifi.unknown = 2
        else:
            status.current_wifi.ssid = self.wifi
        if self.unprotected:
            status.unprotected = 0
        if self.mullvad_table is not None:
            status.mullvad_table = self.mullvad_table
        return status

    def _save_policy(self, policy):
        self.policy.CopyFrom(policy)
        self.policy.supports_split_dns_path_modes = True
        self._settings_changed()
        self._networks_changed()

    def _check_expected(self, request):
        if comparable(request.expected) != comparable(self.policy):
            raise Refusal(Code.ABORTED, "Settings changed")

    def SetLocalNetworkAccess(self, request):
        if not request.HasField("policy"):
            raise Refusal(Code.INVALID_ARGUMENT, "missing local network policy")
        problem = policy_problem(request.policy, self.policy)
        if problem:
            raise Refusal(Code.INVALID_ARGUMENT, problem)
        if request.HasField("expected"):
            self._check_expected(request)
        policy = type(self.policy)()
        policy.CopyFrom(request.policy)
        saved = {tunnel.id: tunnel.conditions for tunnel in self.policy.home_tunnels}
        for tunnel in policy.home_tunnels:
            if self.knows_groups:
                conditions.complete(tunnel.conditions, saved.get(tunnel.id))
                problem = conditions.fault(tunnel.conditions)
            else:
                problem = conditions.forget_groups(tunnel.conditions)
            if problem:
                raise Refusal(Code.INVALID_ARGUMENT, problem)
        self._save_policy(policy)

    def DeleteHomeTunnel(self, request):
        if not request.HasField("expected"):
            raise Refusal(Code.INVALID_ARGUMENT, "missing expected local network policy")
        self._check_expected(request)
        if self.policy.split_dns.enabled and self.policy.split_dns.HasField("home_tunnel"):
            raise Refusal(Code.FAILED_PRECONDITION, "Choose another Home DNS path")
        policy = type(self.policy)()
        policy.CopyFrom(self.policy)
        policy.ClearField("home_tunnels")
        self._save_policy(policy)

    def _replaced_by_import(self):
        """The tunnels, whether they are on or off, and split DNS."""
        policy = comparable(self.policy)
        for tunnel in policy.home_tunnels:
            tunnel.enabled = False
        return list(policy.home_tunnels), policy.split_dns

    def PreviewHomeImport(self, request):
        source = request.WhichOneof("source")
        if source is None:
            raise Refusal(Code.INVALID_ARGUMENT, "missing configuration")
        try:
            tunnel, search, ignored = \
                wireguard.parse_text(request.configuration.utf8) if source == "configuration" \
                else wireguard.parse_manual(request.manual)
        except wireguard.Refused as refused:
            return new("HomeImportResult",
                       {"refusal": {"reason": refused.reason, "field": refused.field,
                                    "fault": refused.fault}})
        draft_id = str(uuid.uuid4())
        self.draft = draft_id, self._replaced_by_import(), tunnel
        shown = {key: value for key, value in tunnel.items()
                 if key not in ("peer_public_key", "conditions")}
        return new("HomeImportResult", {"draft": {
            "draft": {"id": draft_id}, "dns_search": search, "ignored": ignored, **shown}})

    def ConfirmHomeImport(self, request):
        try:
            draft_id = str(uuid.UUID(request.draft.id))
        except ValueError as error:
            raise Refusal(Code.INVALID_ARGUMENT, "Invalid Home draft identifier") from error
        if self.draft is None or self.draft[0] != draft_id:
            raise Refusal(Code.FAILED_PRECONDITION, "Home draft is no longer pending")
        _, expected, values = self.draft
        # The draft stays, for another try.
        if any(ipaddress.ip_interface(each).network.prefixlen == 0
               for each in request.routes.prefixes):
            raise Refusal(Code.INVALID_ARGUMENT, "Invalid route")
        # Only what the import replaces counts, and the second try replaces it.
        sets_split_dns = request.HasField("split_dns")
        now = self._replaced_by_import()
        if expected[0] != now[0] or sets_split_dns and expected[1] != now[1]:
            self.draft = draft_id, now, values
            raise Refusal(Code.ABORTED, "The tunnel was changed meanwhile")
        self.draft = None
        policy = type(self.policy)()
        policy.CopyFrom(self.policy)
        # The tunnel keeps its id, and its keys get another name.
        tunnel_id = policy.home_tunnels[0].id if policy.home_tunnels else str(uuid.uuid4())
        policy.ClearField("home_tunnels")
        update(policy, {"home_tunnels": [
            {**values, "id": tunnel_id, "secret_ref": str(uuid.uuid4())}]})
        if request.HasField("routes"):
            policy.home_tunnels[0].routed_prefixes[:] = request.routes.prefixes
        if request.HasField("split_dns"):
            policy.split_dns.CopyFrom(request.split_dns)
            if policy.split_dns.HasField("home_tunnel"):
                policy.split_dns.home_tunnel.profile_id = tunnel_id
        self._save_policy(policy)

    def CancelHomeImport(self, request):
        if self.draft is not None and self.draft[0] == request.id:
            self.draft = None

    # Tools

    def _route_to(self, address):
        def is_inside(prefixes):
            return next((text for text in prefixes
                         if address in ipaddress.ip_interface(text).network), None)
        for tunnel in self.policy.home_tunnels:
            prefix = is_inside(tunnel.routed_prefixes)
            if prefix is None:
                continue
            # Never a public address, which the router would send past Mullvad.
            if self._ranges_are_direct() and any(address in scope for scope in LOCAL_RANGES):
                return {"kind": "LOCAL_WIFI_DIRECT", "interface_name": "eth0", "range": prefix}
            # Otherwise it is WireGuard or nothing, also while that is off.
            if not tunnel.enabled:
                return {"kind": "BLOCKED", "block_reason": "WIREGUARD_OFF"}
            if self.GetHomeTunnelStatus(None).HasField("paused_by_condition"):
                return {"kind": "BLOCKED", "block_reason": "WIREGUARD_UNAVAILABLE"}
            return {"kind": "WIREGUARD_TUNNEL", "range": prefix, "interface_name": "wg-krtek"}
        for rule in self.policy.rules:
            prefix = is_inside(rule.cidrs)
            if prefix and self._rule_status(rule)["state"] == "FORWARDING":
                return {"kind": "LOCAL_WIFI_DIRECT", "range": prefix, "rule": rule.name,
                        "interface_name": "eth0"}
        phase = self.tunnel.WhichOneof("state")
        if phase == "connected":
            return {"kind": "MULLVAD_VPN", "interface_name": "wg0-mullvad",
                    "relay": self.tunnel.connected.relay_info.location.hostname}
        if phase == "disconnected" and not self.tunnel.disconnected.locked_down:
            return {"kind": "DIRECT_NO_VPN", "interface_name": "eth0"}
        return {"kind": "BLOCKED", "block_reason": "MULLVAD_CONNECTING" if phase == "connecting"
                else "MULLVAD_BLOCKED" if phase == "error" else "KILL_SWITCH"}

    def InspectPingRoute(self, request):
        try:
            address = ipaddress.ip_address(request.destination)
        except ValueError as error:
            raise Refusal(Code.INVALID_ARGUMENT, "Expected a destination IP address") from error
        return new("ToolRouteInfo", self._route_to(address))

    def RunDnsCheck(self, request):
        if not re.fullmatch(r"([a-z0-9_]([a-z0-9-]*[a-z0-9])?\.?)+", request.domain.lower()):
            raise Refusal(Code.INVALID_ARGUMENT, "Expected a DNS domain name")
        split_dns, name = self.policy.split_dns, request.domain.lower().rstrip(".")
        suffix = next((each for each in split_dns.suffixes
                       if name == each or name.endswith("." + each)), None)
        if split_dns.enabled and suffix:
            server = split_dns.home_resolver
            route = {**self._route_to(ipaddress.ip_address(server)), "suffix": suffix}
        else:
            server, route = ("10.64.0.1", {"kind": "MULLVAD_VPN_DNS", "interface_name": "wg0-mullvad"}) \
                if self.tunnel.HasField("connected") \
                else ("192.168.1.1", {"kind": "SYSTEM_DNS_DIRECT", "interface_name": "eth0"})
        answer = lambda ipv6, addresses: {  # noqa: E731
            "ipv6": ipv6, "outcome": "RESPONSE", "response_code": 0, "addresses": addresses,
            "latency_ms": 12, "server": server, "route": route}
        return new("DnsCheckResponse",
                   {"answers": [answer(False, ["192.0.2.10"]), answer(True, [])]})


def new_queue(listeners):
    queue = asyncio.Queue()
    listeners.add(queue)
    return queue
