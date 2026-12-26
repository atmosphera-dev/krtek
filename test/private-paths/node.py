#!/usr/bin/env python3
"""One simulated host: echo and DNS servers plus a witness of every IP packet.

Runs inside a network namespace. The witness log is the evidence the checks
use: it records what actually arrived, whatever the client believes it sent.
"""

import argparse
import json
import os
import socket
import struct
import threading
import time
import traceback

LOCK = threading.Lock()


def log(file, **event):
    with LOCK:
        file.write(json.dumps({"ts": time.time(), **event}) + "\n")
        file.flush()


def or_die(target, *arguments):
    """A server that stopped working must not look like one that received nothing."""
    try:
        target(*arguments)
    except BaseException:
        traceback.print_exc()
    os._exit(1)


NAME_PORTS = (53, 5353, 5355)  # DNS, and the two that ask everybody on the link


def asked_name(proto, dport, payload):
    """The name in a query, so that one sent to an address without a server is seen too."""
    if proto != socket.IPPROTO_UDP or dport not in NAME_PORTS or len(payload) < 25:
        return None
    try:
        return question(payload[8:])[0] if payload[12:14] != b"\0\0" else None
    except (IndexError, struct.error):
        return None


def refused_port(proto, payload):
    """For an ICMP "unreachable": the port of the packet it complains about."""
    quoted = payload[8:]
    if proto != socket.IPPROTO_ICMP or payload[:1] != b"\3" or len(quoted) < 28 or quoted[9] != socket.IPPROTO_UDP:
        return None
    return ports(quoted[9], quoted[(quoted[0] & 15) * 4 :])[1]


def ports(proto, payload):
    if proto in (socket.IPPROTO_TCP, socket.IPPROTO_UDP) and len(payload) >= 4:
        return struct.unpack("!HH", payload[:4])
    return None, None


def parse(packet):
    """Return the fields the checks need from a raw IPv4 or IPv6 packet."""
    if len(packet) < 20:
        return None
    version = packet[0] >> 4
    if version == 4:
        header = (packet[0] & 15) * 4
        fragment = struct.unpack("!H", packet[6:8])[0]
        first = fragment & 0x1FFF == 0
        proto, src, dst = packet[9], packet[12:16], packet[16:20]
        family, fragmented = socket.AF_INET, bool(fragment & 0x3FFF)
        size = struct.unpack("!H", packet[2:4])[0]
        payload = packet[header:]
    elif version == 6 and len(packet) >= 40:
        proto, src, dst, payload = packet[6], packet[8:24], packet[24:40], packet[40:]
        family, fragmented, first = socket.AF_INET6, proto == 44, True
        size = 40 + struct.unpack("!H", packet[4:6])[0]
        if fragmented and len(payload) >= 8:
            proto, first = payload[0], struct.unpack("!H", payload[2:4])[0] >> 3 == 0
            payload = payload[8:]
    else:
        return None
    sport, dport = ports(proto, payload) if first else (None, None)
    return {
        "proto": proto,
        "src": socket.inet_ntop(family, src),
        "dst": socket.inet_ntop(family, dst),
        "sport": sport,
        "dport": dport,
        "size": size,
        "frag": fragmented,
        "name": asked_name(proto, dport, payload),
        "refuses": refused_port(proto, payload),
    }


def expected_on_management(fields):
    """The operator's SSH session, address renewal and IPv6 housekeeping."""
    if fields["sport"] == 22 or fields["dport"] == 67 or fields["proto"] in (0, socket.IPPROTO_ICMPV6):
        return True
    # "Port unreachable" for a DHCP answer that came after NetworkManager stopped listening.
    return fields["refuses"] == 68


def witness_leaving(device, out):
    """What this machine really sends on `device`, after its firewall."""
    sock = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(3))
    sock.bind((device, 3))
    while True:
        packet, (_, _, kind, *_) = sock.recvfrom(65535)
        fields = parse(packet)
        if fields and kind == socket.PACKET_OUTGOING and not expected_on_management(fields):
            log(out, kind="packet", iface=device, out=False, **fields)


def witness(out):
    sock = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(3))
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 16 << 20)
    while True:
        packet, (iface, _, kind, *_) = sock.recvfrom(65535)
        fields = parse(packet)
        # Loopback carries only this host's own answers.
        if fields and iface != "lo":
            log(out, kind="packet", iface=iface, out=kind == socket.PACKET_OUTGOING,
                other=kind == socket.PACKET_OTHERHOST, **fields)


def family_of(address):
    return socket.AF_INET6 if ":" in address else socket.AF_INET


def bound(address, port, kind):
    sock = socket.socket(family_of(address), kind)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    sock.bind((address, port))
    return sock


def echo_udp(name, address, out):
    sock = bound(address, 7, socket.SOCK_DGRAM)
    while True:
        data, peer = sock.recvfrom(65535)
        log(out, kind="udp", to=address, src=peer[0], token=data[:40].decode("ascii", "replace"), size=len(data))
        sock.sendto(json.dumps({"node": name, "to": address, "saw": peer[0], "size": len(data)}).encode(), peer)


def echo_tcp(name, address, out):
    sock = bound(address, 7, socket.SOCK_STREAM)
    sock.listen(64)

    def serve(conn, peer):
        with conn:
            conn.settimeout(30)
            total, token = 0, b""
            try:
                # The client half-closes when done.
                while data := conn.recv(65536):
                    token, total = token or data[:40], total + len(data)
                conn.sendall(json.dumps({"node": name, "to": address, "saw": peer[0], "size": total}).encode())
            except OSError:
                pass
            log(out, kind="tcp", to=address, src=peer[0], token=token.decode("ascii", "replace"), size=total)

    while True:
        conn, peer = sock.accept()
        threading.Thread(target=serve, args=(conn, peer), daemon=True).start()


def question(message):
    labels, at = [], 12
    while message[at]:
        labels.append(message[at + 1 : at + 1 + message[at]].decode("ascii", "replace"))
        at += 1 + message[at]
    qtype = struct.unpack("!H", message[at + 1 : at + 3])[0]
    return ".".join(labels).lower(), qtype, message[12 : at + 5]


def dns_answer(message, address):
    """Answer A and AAAA questions with the address that identifies this server."""
    _, qtype, raw = question(message)
    answers = b""
    if qtype == 1:
        answers = b"\xc0\x0c" + struct.pack("!HHIH", 1, 1, 0, 4) + socket.inet_aton(address)
    elif qtype == 28:
        address6 = "2001:db8:80::" + address.rsplit(".", 1)[1]
        answers = b"\xc0\x0c" + struct.pack("!HHIH", 28, 1, 0, 16) + socket.inet_pton(socket.AF_INET6, address6)
    header = message[:2] + struct.pack("!HHHHH", 0x8580, 1, 1 if answers else 0, 0, 0)
    return header + raw + answers


def dns_udp(address, answer, out):
    sock = bound(address, 53, socket.SOCK_DGRAM)
    while True:
        data, peer = sock.recvfrom(4096)
        log(out, kind="dns", over="udp", to=address, src=peer[0], name=question(data)[0])
        sock.sendto(dns_answer(data, answer), peer)


def dns_tcp(address, answer, out):
    sock = bound(address, 53, socket.SOCK_STREAM)
    sock.listen(64)

    def serve(conn, peer):
        with conn, conn.makefile("rb") as stream:
            conn.settimeout(10)
            try:
                while len(size := stream.read(2)) == 2:
                    data = stream.read(struct.unpack("!H", size)[0])
                    log(out, kind="dns", over="tcp", to=address, src=peer[0], name=question(data)[0])
                    reply = dns_answer(data, answer)
                    conn.sendall(struct.pack("!H", len(reply)) + reply)
            except OSError:
                pass

    while True:
        conn, peer = sock.accept()
        threading.Thread(target=serve, args=(conn, peer), daemon=True).start()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("log")
    parser.add_argument("--echo", action="append", default=[])
    parser.add_argument("--dns", action="append", default=[])
    parser.add_argument("--answer", default="0.0.0.0", help="A record that identifies this DNS server")
    parser.add_argument("--leaving", help="only watch what this machine sends on this device")
    args = parser.parse_args()
    out = open(args.log, "a", encoding="ascii")

    jobs = [(witness_leaving, (args.leaving, out))] if args.leaving else [(witness, (out,))]
    for address in args.echo:
        jobs += [(echo_udp, (args.name, address, out)), (echo_tcp, (args.name, address, out))]
    for address in args.dns:
        jobs += [(dns_udp, (address, args.answer, out)), (dns_tcp, (address, args.answer, out))]
    for target, arguments in jobs:
        threading.Thread(target=or_die, args=(target, *arguments), daemon=True).start()
    threading.Event().wait()


if __name__ == "__main__":
    main()
