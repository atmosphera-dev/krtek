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
GET_INTERFACE, GET_STATION, GET_SCAN = 5, 17, 32
IFINDEX, IFNAME, IFTYPE, MAC, STATION_INFO, BSS, SSID = 3, 4, 5, 6, 21, 47, 52
STATION_FLAGS, ASSOCIATED_AT = 17, 42
AUTHORIZED = 1 << 1
BSS_ELEMENTS, BSS_STATUS = 6, 9
ASSOCIATED = 1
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


def associated_ssid(sock, wifi, index):
    """The name in the scan entry of the access point this interface is associated with."""
    for answer in request(sock, wifi, GET_SCAN, DUMP, attribute(IFINDEX, index)):
        bss = attributes(attributes(answer).get(BSS, b""))
        if bss.get(BSS_STATUS) == struct.pack("I", ASSOCIATED):
            elements, at = bss.get(BSS_ELEMENTS, b""), 0
            while at + 2 <= len(elements):
                kind, size = elements[at], elements[at + 1]
                if kind == 0:
                    return elements[at + 2 : at + 2 + size]
                at += 2 + size
    return b""


def association(sock, wifi, index):
    """The access point an interface is associated with, and since when by the kernel's clock.

    The time makes it unique: coming back to the same access point gives another one.
    Returns None until the access point has proven that it knows the network's key.
    """
    for answer in request(sock, wifi, GET_STATION, DUMP, attribute(IFINDEX, struct.pack("I", index))):
        found = attributes(answer)
        info = attributes(found.get(STATION_INFO, b""))
        flags = struct.unpack("II", info.get(STATION_FLAGS, bytes(8)))
        if flags[0] & flags[1] & AUTHORIZED and MAC in found:
            return found[MAC].hex(":"), struct.unpack("Q", info.get(ASSOCIATED_AT, bytes(8)))[0]
    return None


def names(sock, wifi):
    """The interface itself carries the name only when the kernel did the connecting, as
    with iwd. wpa_supplicant associates by itself, and then only the scan entry has it."""
    connected = {}
    for answer in request(sock, wifi, GET_INTERFACE, DUMP):
        found = attributes(answer)
        if IFNAME in found and struct.unpack("I", found[IFTYPE])[0] == STATION:
            ssid = found.get(SSID) or associated_ssid(sock, wifi, found[IFINDEX])
            if ssid:
                # An SSID is bytes, not text.
                connected[found[IFNAME].rstrip(b"\0").decode()] = ssid.decode("utf-8", "backslashreplace")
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
