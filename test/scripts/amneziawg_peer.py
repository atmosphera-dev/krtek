#!/usr/bin/env python3
"""The amneziawg-go side of the home tunnel's reference cases.

amneziawg_peer.sh calls this to configure the server over UAPI, to answer UDP inside the
tunnel and to check what crossed the wire. The client's settings are written separately in
home_amneziawg_reference.rs, so both sides must agree on their own.
"""

import argparse
import base64
from dataclasses import dataclass, replace
import json
from pathlib import Path
import selectors
import socket
import struct
import threading
import zlib

CLIENT, SERVER = "10.77.20.1", "10.77.20.2"
PORT, MARKER_PORT = 51820, 9
CAPTURE_END = b"capture end"
ECHO_ADDRESSES = ("203.0.113.20", "2001:db8:240::20")
ALLOWED_IPS = ("10.12.34.56/32", "fd00:1234::56/128")
# The test's packet helper puts this many bytes in front of its text.
FILLER = 12
UAPI_SOCKET = "/var/run/amneziawg/awg0.sock"

SIZES = {"initiation": 148, "response": 92, "cookie": 64, "data": 32}
I1_RANDOM = 2
I1_FIXED = bytes.fromhex(
    "858000010001000000000669636c6f756403636f6d0000010001c00c000100010000105a00044d583737"
)


class CheckError(ValueError):
    pass


def need(condition, message):
    if not condition:
        raise CheckError(message)


@dataclass(frozen=True)
class Settings:
    """S1-S4 and H1-H4, and what the client sends before each initiation."""

    s: tuple = (0, 0, 0, 0)
    h: tuple = ((1, 1), (2, 2), (3, 3), (4, 4))
    protected: bool = False
    trailers: bool = False
    i1: bool = False
    junk: tuple = (0, 0, 0)
    server: tuple = ()


FIXED_H = tuple((1000000 + i, 1000000 + i) for i in range(1, 5))
# Every value is the header of some packet, a quarter of them for each kind.
QUARTER_H = tuple((i << 30, (i + 1 << 30) - 1) for i in range(4))
RANGED_H = tuple((i * 100000, i * 100000 + 99999) for i in range(1, 5))
V1 = Settings(s=(15, 33, 0, 0), h=FIXED_H, junk=(4, 40, 70))
V3 = Settings(
    s=(12, 12, 12, 12), protected=True, trailers=True, i1=True, junk=(5, 10, 50),
    server=(
        "disable_cookies=1", "content_padding_addition=10-100", "rekey_after_time=100-120",
        "rekey_timeout=3-7", "reject_after_time=150-180", "keepalive_timeout=5-15",
        "max_handshake_attempts=15-20",
    ),
)
# What the client imports in cases 11 to 14 and 17, in the form of Amnezia's templates.
IMPORT_CONNECTION = """
[Peer]
PublicKey = {server_public_key}
PresharedKey = {preshared_key}
AllowedIPs = 0.0.0.0/0, ::/0
Endpoint = {endpoint}
"""
IMPORT_INTERFACE = """[Interface]
Address = 10.12.34.56/32, fd00:1234::56/128
DNS = $PRIMARY_DNS, $SECONDARY_DNS
PrivateKey = {client_key}
"""
IMPORT_I1 = (
    "I1 = <r 2><b 0x858000010001000000000669636c6f756403636f6d"
    "0000010001c00c000100010000105a00044d583737>\n"
)
IMPORTS = {
    # AmneziaWG 1.0
    "11": IMPORT_INTERFACE + """Jc = 4
Jmin = 10
Jmax = 50
S1 = 15
S2 = 33
H1 = 1000001
H2 = 1000002
H3 = 1000003
H4 = 1000004
I1 =
I2 =
""" + IMPORT_CONNECTION + "PersistentKeepalive = 25\n",
    # AmneziaWG 2.0
    "12": IMPORT_INTERFACE + """Jc = 4
Jmin = 10
Jmax = 50
S1 = 15
S2 = 33
S3 = 47
S4 = 16
H1 = 100000-199999
H2 = 200000-299999
H3 = 300000-399999
H4 = 400000-499999
""" + IMPORT_I1 + "HeaderProtectionKey =\nRekeyTimeout =\n" + IMPORT_CONNECTION + "PersistentKeepalive =\n",
    # AmneziaWG 3.1
    "13": IMPORT_INTERFACE + """Jc = 5
Jmin = 10
Jmax = 50
S1 = 12
S2 = 12
S3 = 12
S4 = 12
H1 = 1
H2 = 2
H3 = 3
H4 = 4
""" + IMPORT_I1 + """HeaderProtectionKey = {header_key}
ContentPaddingAddition = 10-100
RekeyAfterTime = 100-120
RekeyTimeout = 3-7
RejectAfterTime = 150-180
KeepaliveTimeout = 5-15
MaxHandshakeAttempts = 15-20
RandomTrailers = on
DisableCookies = on
""" + IMPORT_CONNECTION + "PersistentKeepalive = 25-35\n",
}
# Case 14 is case 13 shared as a link.
IMPORTS["14"] = IMPORTS["13"]
# Case 17 is case 13 through Mullvad.
IMPORTS["17"] = IMPORTS["13"]
CASES = {
    "1": V1,
    "2": replace(V1, i1=True),
    "3": Settings(s=(15, 33, 47, 60), h=RANGED_H, junk=(4, 40, 70)),
    "4": V3,
    "5": replace(V1, server=(
        "jc=4", "jmin=40", "jmax=70",
        "rekey_timeout=1", "keepalive_timeout=1", "reject_after_time=6",
    )),
    "6": Settings(s=(15, 33, 47, 60), h=FIXED_H, protected=True, server=("disable_cookies=0",)),
    "7a": V3,
    "7b": V1,
    "8": Settings(
        s=(12, 12, 12, 12), protected=True, trailers=True, server=("keepalive_timeout=1",)
    ),
    "10": V3,
    "11": replace(V1, junk=(4, 10, 50)),
    "12": Settings(s=(15, 33, 47, 16), h=RANGED_H, i1=True, junk=(4, 10, 50)),
    "13": V3,
    "14": V3,
    # Most data packets have the length and header of a handshake or cookie as well.
    "15a": Settings(s=(15, 33, 47, 60), h=QUARTER_H, trailers=True),
    "15b": Settings(s=(15, 33, 47, 60), h=QUARTER_H, trailers=True, protected=True),
    # The same without trailers: only data packets of exactly the right size do.
    "16a": Settings(s=(48, 40, 84, 36), h=QUARTER_H),
    "16b": Settings(s=(48, 40, 84, 36), h=QUARTER_H, protected=True),
    "17": V3,
    # The tunnel through Mullvad is stopped while it sends: turned off, or Mullvad drops.
    "18a": V3,
    "18b": V3,
}
STOP_CASES = ("18a", "18b")
STOPS = 200
LOOK_ALIKE_CASES = ("15a", "15b", "16a", "16b")
LOOK_ALIKES = 10000
# The client overwrites part of a handshake with this before it asks for its injection.
DAMAGE = b"DAMAGED!"
DAMAGE_OFFSET = 20


def client_settings(case):
    """What the client uses. Only case 7b differs from the server in more than the key."""
    settings = CASES[case]
    if case == "7b":
        return replace(settings, h=((1000009, 1000009),) + settings.h[1:])
    return settings


def server_frame(case, private_key, client_public_key, header_key, preshared_key):
    settings = CASES[case]
    lines = ["set=1", f"private_key={private_key.hex()}", f"listen_port={PORT}",
             "replace_peers=true"]
    lines += [f"s{i}={size}" for i, size in enumerate(settings.s, 1)]
    lines += [f"h{i}={low}-{high}" if low != high else f"h{i}={low}"
              for i, (low, high) in enumerate(settings.h, 1)]
    if settings.protected:
        lines.append(f"header_protection_key={header_key.hex()}")
    if settings.trailers:
        lines.append("random_trailers=1")
    lines += settings.server
    lines.append(f"public_key={client_public_key.hex()}")
    if case in IMPORTS:
        lines.append(f"preshared_key={preshared_key.hex()}")
    lines.append("replace_allowed_ips=true")
    lines += [f"allowed_ip={address}" for address in ALLOWED_IPS]
    return "\n".join(lines) + "\n\n"


def client_config(case, endpoint, **keys):
    """What a user would import: a configuration in the form of Amnezia's templates, or a link."""
    config = IMPORTS[case].format(endpoint=endpoint, **keys)
    return amnezia_link(config) if case == "14" else config


def amnezia_link(config):
    """Share a configuration as Amnezia does: JSON, Qt's qCompress, and Base64url without padding."""
    last_config = json.dumps({"config": config}, separators=(",", ":"))
    text = json.dumps({
        "containers": [{"awg": {"last_config": last_config}, "container": "amnezia-awg2"}],
        "defaultContainer": "amnezia-awg2",
        "format_version": 1,
    }, indent=4).encode()
    payload = struct.pack(">I", len(text)) + zlib.compress(text, 8)
    return "vpn://" + base64.urlsafe_b64encode(payload).decode().rstrip("=")


def read_key(path):
    key = base64.b64decode(Path(path).read_text(encoding="ascii").strip(), validate=True)
    need(len(key) == 32, "expected a 32-byte key")
    return key


def uapi_request(frame):
    with socket.socket(socket.AF_UNIX) as uapi:
        uapi.settimeout(5)
        uapi.connect(UAPI_SOCKET)
        uapi.sendall(frame.encode())
        reply = b""
        while not reply.endswith(b"\n\n"):
            part = uapi.recv(4096)
            need(part, "the server closed its UAPI socket")
            reply += part
    return reply.decode()


def configure(frame):
    reply = uapi_request(frame)
    need(reply == "errno=0\n\n", f"the server refused its settings: {reply.strip()}")


def echo_delay(payload):
    """Seconds to wait before echoing, or None to stay silent."""
    text = payload[FILLER:]
    if text.startswith(b"SILENT"):
        return None
    return 7 if text.startswith(b"LATER7") else 0


def burst(text):
    """The packets a request asks for: each has its number and the size named there."""
    first, = struct.unpack_from(">I", text, len(b"BURST"))
    sizes = struct.iter_unpack(">H", text[len(b"BURST") + 4:])
    return [struct.pack(">I", first + i) + bytes(size - 4) for i, (size,) in enumerate(sizes)]


def client_endpoint(state):
    """Where the server sends its packets for the only peer, from its UAPI state."""
    endpoint = next(line[len("endpoint="):] for line in state.splitlines() if line.startswith("endpoint="))
    host, port = endpoint.rsplit(":", 1)
    return host, int(port)


def inject(datagram):
    """Send a datagram to the client from the server's own address and port."""
    host, port = client_endpoint(uapi_request("get=1\n\n"))
    header = struct.pack(">HHHH", PORT, port, 8 + len(datagram), 0)
    with socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_UDP) as raw:
        raw.sendto(header + datagram, (host, 0))


def special_replies(text, answered):
    """What to send for a request of the look-alike cases, or None for any other text."""
    if text.startswith(b"INJECT"):
        inject(text[len(b"INJECT"):])
        return [b"INJECTED"]
    if text.startswith(b"BURST"):
        # The client repeats its requests, and each burst may only be sent once.
        if text in answered:
            return []
        answered.add(text)
        return burst(text)
    return None


def echo(ready):
    answered = set()
    selector = selectors.DefaultSelector()
    for address in ECHO_ADDRESSES:
        family = socket.AF_INET6 if ":" in address else socket.AF_INET
        peer = socket.socket(family, socket.SOCK_DGRAM)
        peer.bind((address, 53))
        selector.register(peer, selectors.EVENT_READ)
    Path(ready).touch()
    while True:
        for key, _ in selector.select():
            payload, source = key.fileobj.recvfrom(65535)
            replies = special_replies(payload[FILLER:], answered)
            if replies is not None:
                for reply in replies:
                    key.fileobj.sendto(reply, source)
                continue
            delay = echo_delay(payload)
            if delay == 0:
                key.fileobj.sendto(payload, source)
            elif delay is not None:
                threading.Timer(delay, key.fileobj.sendto, (payload, source)).start()


def chacha20_block(key, counter, nonce):
    """RFC 8439, section 2.3."""
    def quarter(x, a, b, c, d):
        for first, second, target, shift in ((a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)):
            x[first] = (x[first] + x[second]) & 0xFFFFFFFF
            mixed = x[target] ^ x[first]
            x[target] = ((mixed << shift) | (mixed >> (32 - shift))) & 0xFFFFFFFF

    start = list(struct.unpack("<16I", b"expand 32-byte k" + key + struct.pack("<I", counter) + nonce))
    state = start[:]
    for _ in range(10):
        for column in range(4):
            quarter(state, column, column + 4, column + 8, column + 12)
        for column in range(4):
            quarter(state, column, (column + 1) % 4 + 4, (column + 2) % 4 + 8, (column + 3) % 4 + 12)
    return struct.pack("<16I", *((a + b) & 0xFFFFFFFF for a, b in zip(state, start)))


def classify(payload, settings, key):
    """Name the packet by the rules of the reference: size and header, in this order."""
    mask = chacha20_block(key, 0, payload[:12])[:4] if settings.protected and len(payload) >= 12 else bytes(4)
    for (name, size), padding, (low, high) in zip(SIZES.items(), settings.s, settings.h):
        expected = padding + size
        longer = name == "data" or settings.trailers
        if len(payload) != expected and not (longer and len(payload) > expected):
            continue
        header = bytes(a ^ b for a, b in zip(payload[padding:padding + 4], mask))
        if low <= int.from_bytes(header, "little") <= high:
            return name
    return "other"


def has_mac2(payload, settings, key):
    """Whether an initiation carries a nonzero mac2."""
    padding, size = settings.s[0], SIZES["initiation"]
    message = payload[padding:padding + size]
    if settings.protected:
        stream = b"".join(chacha20_block(key, i, payload[:12]) for i in range(3))
        message = bytes(a ^ b for a, b in zip(message, stream))
    return any(message[-16:])


@dataclass(frozen=True)
class Datagram:
    from_client: bool
    port: int  # The client's side.
    payload: bytes
    ip_size: int = 0
    marker: bool = False


def parse_capture(data):
    """Datagrams between both peers from a little-endian Ethernet pcap file."""
    need(data[:4] in (b"\xd4\xc3\xb2\xa1", b"\x4d\x3c\xb2\xa1"), "not a pcap file")
    need(struct.unpack_from("<I", data, 20)[0] == 1, "not an Ethernet capture")
    datagrams, offset = [], 24
    while offset < len(data):
        captured, original = struct.unpack_from("<II", data, offset + 8)
        frame = data[offset + 16:offset + 16 + captured]
        offset += 16 + captured
        need(captured == original == len(frame), "a frame was not captured in full")
        if frame[12:14] != b"\x08\x00":
            continue
        ip = frame[14:]
        source, target = socket.inet_ntoa(ip[12:16]), socket.inet_ntoa(ip[16:20])
        if {source, target} != {CLIENT, SERVER}:
            continue
        need(struct.unpack_from(">H", ip, 6)[0] & 0x3FFF == 0, "an IP packet was fragmented")
        size = struct.unpack_from(">H", ip, 2)[0]
        header = (ip[0] & 15) * 4
        if ip[9] != socket.IPPROTO_UDP:
            continue
        ports = struct.unpack_from(">HH", ip, header)
        from_client = source == CLIENT
        port, server_port = ports if from_client else ports[::-1]
        if server_port not in (PORT, MARKER_PORT):
            continue
        datagrams.append(Datagram(
            from_client, port, ip[header + 8:size], size, server_port == MARKER_PORT
        ))
    return datagrams


def complete(datagrams):
    """The datagrams before the end marker, which has to be the last one captured."""
    need(datagrams and datagrams[-1].marker and datagrams[-1].payload == CAPTURE_END,
         "the capture does not end with its marker")
    return datagrams[:-1]


def check_prelude(sent, settings):
    """Everything up to the first initiation: I1, junk, initiation, in this order."""
    count, low, high = settings.junk
    names = ["i1"] * settings.i1 + ["junk"] * count + ["initiation"]
    need(len(sent) >= len(names), "the client sent less than one initiation with its prelude")
    for name, (kind, datagram) in zip(names, sent):
        payload = datagram.payload
        if name == "i1":
            found = len(payload) == I1_RANDOM + len(I1_FIXED) and payload[I1_RANDOM:] == I1_FIXED
        elif name == "junk":
            found = kind == "other" and low <= len(payload) <= high
        else:
            found = kind == name
        need(found, f"expected {'-'.join(names)}, but {name} is missing")


def check_tunnel(sent, received, settings):
    check_prelude(sent, settings)
    for direction in (sent, received):
        need(sum(kind == "data" for kind, _ in direction) >= 1000, "expected 1000 data packets each way")
    need(received[0][0] == "response", "the server's first packet is not a response")


def check_full_size(datagrams, size):
    for from_client in (True, False):
        largest = max(d.ip_size for d in datagrams if d.from_client == from_client)
        need(largest == size, f"the largest IP packet has {largest} bytes, not {size}")


def check_no_wireguard_type(datagrams):
    need(all(d.payload[:4] not in [bytes((i, 0, 0, 0)) for i in range(1, 5)] for d in datagrams),
         "a packet starts with a WireGuard type")


def check_server_rekey(kinds):
    """The server's initiation, the client's response, then data from the server."""
    names = [(d.from_client, kind) for kind, d in kinds]
    need((False, "initiation") in names, "the server started no handshake")
    start = names.index((False, "initiation"))
    need((True, "response") in names[start:], "the client did not answer the server's handshake")
    answer = names.index((True, "response"), start)
    need((False, "data") in names[answer:], "no data followed the server's handshake")


def check_cookie(kinds, settings, key):
    """The client's port is the one that got a response; the other one only floods."""
    ports = {d.port for kind, d in kinds if kind == "response" and not d.from_client}
    need(len(ports) == 1, "expected a response on exactly one client port")
    port = ports.pop()
    client = [(d.from_client, kind, d) for kind, d in kinds if d.port == port]
    order = [(from_client, kind) for from_client, kind, _ in client[:4]]
    need(order == [(True, "initiation"), (False, "cookie"), (True, "initiation"), (False, "response")],
         f"unexpected handshake order {order}")
    need([kind for _, kind, _ in client].count("cookie") == 1, "expected one cookie reply")
    need(len(client[1][2].payload) == 111, "the cookie reply does not have 111 bytes")
    need(not has_mac2(client[0][2].payload, settings, key), "the first initiation has a mac2")
    need(has_mac2(client[2][2].payload, settings, key), "the second initiation has no mac2")
    response = next(i for i, (kind, d) in enumerate(kinds) if d is client[3][2])
    need(any(kind == "cookie" and d.port != port for kind, d in kinds[response:]),
         "the server had stopped asking for cookies")


def check_refused(sent, received, settings):
    check_prelude(sent, settings)
    count = sum(kind == "initiation" for kind, _ in sent)
    need(count >= 2, "the client did not retry")
    need(all(kind in ("initiation", "other") for kind, _ in sent), "the client sent data")
    need(not received, "the server answered")


def check_idle(sent, received, settings):
    need([kind for kind, _ in sent] == ["initiation", "data", "data", "data"],
         "expected initiation, keepalive, data and one keepalive from the client")
    need([kind for kind, _ in received] == ["response", "data"],
         "expected a response and one keepalive from the server")
    empty = settings.s[3] + SIZES["data"]
    need(len(received[1][1].payload) > empty, "the server's keepalive had no zero filling")
    need(len(sent[3][1].payload) == empty, "the client's last packet is not a keepalive")


def check_carrier_port(datagrams):
    """Everything the client sends has to leave from the socket of the Mullvad carrier."""
    mark = next((d.payload for d in datagrams if d.marker), b"")
    need(mark.startswith(b"carrier port "), "the port of the Mullvad carrier is missing")
    port = int(mark.rsplit(b" ", 1)[1])
    outside = sum(d.from_client and not d.marker and d.port != port for d in datagrams)
    need(not outside, f"{outside} packets left outside the Mullvad carrier")


def check_stops(datagrams):
    """Count what leaves through Mullvad after each stop, by the marks in the capture."""
    check_carrier_port(datagrams)
    stops, state = [], None
    for d in datagrams:
        if d.marker:
            state = d.payload.decode()
            if state == "tunnel on":
                stops.append(dict.fromkeys(("tunnel on", "tunnel off", "tunnel stopped"), 0))
        elif d.from_client:
            need(stops and state in stops[-1], f"a packet left while the state was {state}")
            stops[-1][state] += 1
    need(state == "end of the stops" and len(stops) == STOPS, f"expected {STOPS} stops, not {len(stops)}")
    need(all(stop["tunnel on"] >= 64 for stop in stops), "the tunnel was stopped while it was idle")
    late = [stop["tunnel off"] + stop["tunnel stopped"] for stop in stops]
    joined = sum(stop["tunnel stopped"] for stop in stops)
    need(not any(late), f"{sum(late)} packets left after the tunnel was off, in {sum(map(bool, late))} of "
         f"{len(stops)} stops, at most {max(late)}; {joined} of them after it had stopped")
    return f"stops={len(stops)} sent={sum(stop['tunnel on'] for stop in stops)} late=0"


def check_nested(datagrams, sent, received, settings):
    check_carrier_port(datagrams)
    markers = [(i, d.payload) for i, d in enumerate(datagrams) if d.marker and d.from_client][1:]
    need([text for _, text in markers] == [b"carrier connected", b"carrier dropped"],
         "the markers of the Mullvad carrier are missing")
    wire = [i for i, d in enumerate(datagrams) if d.from_client and not d.marker]
    need(wire, "the client sent nothing")
    need(markers[0][0] < wire[0], "a packet left before the carrier connected")
    need(wire[-1] < markers[1][0], "a packet left after the carrier dropped")
    check_prelude(sent, settings)
    need(any(kind == "data" for kind, _ in received), "the server sent no data")


def is_damaged(payload, settings):
    """Whether a datagram is a handshake packet the client damaged."""
    return any(payload[padding + DAMAGE_OFFSET:].startswith(DAMAGE) for padding in settings.s[:2])


def check_look_alikes(received, settings):
    """A receiver that stops at the first kind that fits loses every look-alike."""
    damaged = [i for i, (_, d) in enumerate(received) if is_damaged(d.payload, settings)]
    need(damaged, "no damaged handshake was sent")
    before, after = received[:damaged[0]], received[damaged[-1] + 1:]
    look_alikes = sum(kind != "data" for kind, _ in before)
    need(len(before) >= LOOK_ALIKES, f"expected {LOOK_ALIKES} data packets from the server")
    need(look_alikes >= LOOK_ALIKES // 5, f"only {look_alikes} data packets look like another kind")
    need(after, "the server sent nothing after the damaged handshakes")
    return f"look_alikes={look_alikes} of {len(before)}, damaged={len(damaged)}, after={len(after)}"


def check(case, datagrams, key):
    if case in STOP_CASES:
        return check_stops(datagrams)
    settings = client_settings(case)
    wire = [d for d in datagrams if not d.marker]
    kinds = [(classify(d.payload, settings, key), d) for d in wire]
    sent = [(kind, d) for kind, d in kinds if d.from_client]
    received = [(kind, d) for kind, d in kinds if not d.from_client]
    if case in ("1", "2", "3", "4", *IMPORTS):
        check_tunnel(sent, received, settings)
    if case == "3":
        check_full_size(wire, 1500)
    if case == "17":
        # Inside Mullvad the outer packet is 1380 bytes long, and the test's carrier adds none.
        check_full_size(wire, 1380)
    if case in ("4", "10", "13", "14", "17"):
        check_no_wireguard_type(wire)
    if case == "5":
        check_server_rekey(kinds)
    if case == "6":
        check_cookie(kinds, settings, key)
    if case in ("7a", "7b"):
        check_refused(sent, received, settings)
    if case == "8":
        check_idle(sent, received, settings)
    if case in ("10", "17"):
        check_nested(datagrams, sent, received, settings)
    if case in LOOK_ALIKE_CASES:
        return check_look_alikes(received, settings)
    return " ".join([summary("client", sent), summary("server", received)])


def summary(name, direction):
    kinds = [kind for kind, _ in direction]
    counts = ",".join(f"{kind}={kinds.count(kind)}" for kind in [*SIZES, "other"] if kind in kinds)
    largest = max((d.ip_size for _, d in direction), default=0)
    return f"{name}[{counts} largest_ip={largest}]"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("configure", "check"):
        command = commands.add_parser(name)
        command.add_argument("case", choices=CASES)
        command.add_argument("--header-key", required=True)
        if name == "configure":
            command.add_argument("--private-key", required=True)
            command.add_argument("--client-public-key", required=True)
            command.add_argument("--preshared-key", required=True)
        else:
            command.add_argument("capture")
    client = commands.add_parser("client-config")
    client.add_argument("case", choices=IMPORTS)
    for name in ("client-key", "server-public-key", "header-key", "preshared-key", "endpoint"):
        client.add_argument(f"--{name}", required=True)
    commands.add_parser("echo").add_argument("ready")
    options = parser.parse_args()
    if options.command == "echo":
        echo(options.ready)
    if options.command == "client-config":
        print(client_config(options.case, options.endpoint, **{
            name: base64.b64encode(read_key(getattr(options, name))).decode()
            for name in ("client_key", "server_public_key", "header_key", "preshared_key")
        }), end="")
        return
    header_key = read_key(options.header_key)
    if options.command == "configure":
        configure(server_frame(options.case, read_key(options.private_key),
                               read_key(options.client_public_key), header_key,
                               read_key(options.preshared_key)))
    else:
        try:
            datagrams = complete(parse_capture(Path(options.capture).read_bytes()))
            print(check(options.case, datagrams, header_key))
        except CheckError as error:
            raise SystemExit(f"case {options.case}: {error}") from None


if __name__ == "__main__":
    main()
