# SPDX-License-Identifier: GPL-3.0-or-later
"""Reads a WireGuard configuration as far as the tests need it."""
import base64
import binascii
import ipaddress

LARGEST = 64 * 1024
INTERFACE = ("PrivateKey", "Address", "DNS", "MTU")
PEER = ("PublicKey", "PresharedKey", "AllowedIPs", "Endpoint", "PersistentKeepalive")
# These may be there several times.
LISTS = ("Address", "DNS", "AllowedIPs")
# The names of the form "Enter manually" for the same things.
MANUAL = {"PrivateKey": "private_key", "Address": "addresses", "DNS": "dns", "MTU": "mtu",
          "PublicKey": "public_key", "PresharedKey": "preshared_key", "AllowedIPs": "allowed_ips",
          "Endpoint": "endpoint", "PersistentKeepalive": "keepalive"}


class Refused(Exception):
    def __init__(self, reason, field="", fault="WRONG"):
        super().__init__(reason)
        self.reason, self.field, self.fault = reason, field, fault


def _items(text):
    return [item.strip() for item in text.split(",") if item.strip()]


def _check(field, convert, text):
    if not text:
        raise Refused("INVALID_FIELD", field, "MISSING")
    try:
        return convert(text)
    except ValueError as error:
        raise Refused("INVALID_FIELD", field) from error


def _key(text):
    try:
        key = base64.b64decode(text, validate=True)
    except binascii.Error as error:
        raise ValueError from error
    if len(key) != 32:
        raise ValueError
    return key


def _endpoint(text):
    host, _, port = text.rpartition(":")
    if not host or not 0 < int(port) <= 0xffff:
        raise ValueError
    if host.startswith("["):
        host = str(ipaddress.IPv6Address(host.strip("[]")))
    return host, int(port)


def _tunnel(values):
    """The fields of HomeTunnel and those that only the preview has."""
    _check("PrivateKey", _key, values.get("PrivateKey", ""))
    prefixes = lambda field: [  # noqa: E731
        str(_check(field, ipaddress.ip_interface, item)) for item in _items(values.get(field, ""))]
    networks = lambda items: [  # noqa: E731
        str(ipaddress.ip_interface(item).network) for item in items]
    host, port = _check("Endpoint", _endpoint, values.get("Endpoint", ""))
    allowed = networks(prefixes("AllowedIPs"))
    dns = _items(values.get("DNS", ""))
    is_server = lambda item: item.replace(".", "").isdigit() or ":" in item  # noqa: E731
    tunnel = {
        "peer_public_key": base64.b64encode(
            _check("PublicKey", _key, values.get("PublicKey", ""))).decode(),
        "addresses": prefixes("Address"),
        "routed_prefixes": [each for each in allowed if not each.endswith("/0")],
        "peer_allowed_ips": allowed, "endpoint_host": host, "endpoint_port": port,
        "dns_servers": [item for item in dns if is_server(item)], "conditions": {},
    }
    for field, name in (("MTU", "mtu"), ("PersistentKeepalive", "persistent_keepalive")):
        if values.get(field):
            tunnel[name] = _check(field, int, values[field])
    return tunnel, [item for item in dns if not is_server(item)]


def parse_text(data):
    """The tunnel, the search domains, and what was ignored."""
    if len(data) > LARGEST:
        raise Refused("TOO_LARGE")
    try:
        text = data.decode()
    except UnicodeDecodeError as error:
        raise Refused("UNRECOGNIZED") from error
    if text.startswith("https://"):
        raise Refused("SUBSCRIPTION")
    if text.startswith("vpn://"):
        raise Refused("DAMAGED")
    section, values, ignored = "", {}, []
    for number, line in enumerate(text.splitlines(), 1):
        line = line.split("#")[0].strip()
        if line.startswith("["):
            section = line.strip("[]")
        elif line:
            key, _, value = (part.strip() for part in line.partition("="))
            if key in {"Interface": INTERFACE, "Peer": PEER}.get(section, ()):
                if key in values and key not in LISTS:
                    raise Refused("INVALID_FIELD", key, "TWICE")
                values[key] = value
            else:
                ignored.append({"section": section, "key": key, "line": number})
    if not values:
        raise Refused("UNRECOGNIZED")
    if "PublicKey" not in values:
        raise Refused("INCOMPLETE")
    return (*_tunnel(values), ignored)


def parse_manual(manual):
    return (*_tunnel({key: getattr(manual, name) for key, name in MANUAL.items()}), [])
