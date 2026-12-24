#!/usr/bin/env python3
"""Reads Wi-Fi names from the kernel, without asking any network manager.

nl80211.py get      print {"wlan1": "HomeNet"} for the connected stations
nl80211.py watch    the same after every connection event, one line each
"""

import json
import socket
import struct
import sys
import time

GENERIC = 16  # NETLINK_GENERIC
REQUEST, DUMP = 1, 0x300
ERROR, DONE = 2, 3
CONTROL, GET_FAMILY = 0x10, 3
FAMILY_ID, FAMILY_NAME, MULTICAST_GROUPS = 1, 2, 7
GET_INTERFACE = 5
IFNAME, IFTYPE, SSID = 4, 5, 52
STATION = 2
EVENTS = {46: "connect", 47: "roam", 48: "disconnect"}
ADD_MEMBERSHIP = 1


def attributes(data):
    found, at = {}, 0
    while at + 4 <= len(data):
        size, kind = struct.unpack_from("HH", data, at)
        if size < 4:
            break
        found[kind & 0x3FFF] = data[at + 4 : at + size]
        at += (size + 3) & ~3
    return found


def attribute(kind, value):
    size = 4 + len(value)
    return struct.pack("HH", size, kind) + value + bytes(-size % 4)


def request(sock, family, command, flags, payload=b""):
    """Send one request and return the payload of every answer."""
    body = struct.pack("BBH", command, 1, 0) + payload
    sock.send(struct.pack("IHHII", 16 + len(body), family, REQUEST | flags, 1, 0) + body)
    answers = []
    while True:
        data, at = sock.recv(65536), 0
        while at < len(data):
            size, kind = struct.unpack_from("IH", data, at)
            if kind == ERROR:
                raise OSError(-struct.unpack_from("i", data, at + 16)[0], "netlink error")
            if kind == DONE:
                return answers
            answers.append(data[at + 20 : at + size])
            at += (size + 3) & ~3
        if not flags & DUMP:
            return answers


def connect():
    sock = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, GENERIC)
    sock.bind((0, 0))
    return sock


def family(sock):
    found = attributes(request(sock, CONTROL, GET_FAMILY, 0, attribute(FAMILY_NAME, b"nl80211\0"))[0])
    groups = {}
    for group in attributes(found[MULTICAST_GROUPS]).values():
        group = attributes(group)
        groups[group[1].rstrip(b"\0").decode()] = struct.unpack("I", group[2])[0]
    return struct.unpack("H", found[FAMILY_ID])[0], groups


def names(sock, wifi):
    connected = {}
    for answer in request(sock, wifi, GET_INTERFACE, DUMP):
        found = attributes(answer)
        if IFNAME in found and struct.unpack("I", found[IFTYPE])[0] == STATION and found.get(SSID):
            # An SSID is bytes, not text.
            connected[found[IFNAME].rstrip(b"\0").decode()] = found[SSID].decode("utf-8", "backslashreplace")
    return connected


def main():
    sock = connect()
    wifi, groups = family(sock)
    if sys.argv[1] == "get":
        print(json.dumps(names(sock, wifi)))
        return
    events = connect()
    events.setsockopt(270, ADD_MEMBERSHIP, groups["mlme"])
    print(json.dumps({"ts": time.time(), "event": "start", "names": names(sock, wifi)}), flush=True)
    while True:
        data = events.recv(65536)
        event = EVENTS.get(data[16])
        if event:
            print(json.dumps({"ts": time.time(), "event": event, "names": names(sock, wifi)}), flush=True)


if __name__ == "__main__":
    main()
