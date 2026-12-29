#!/usr/bin/env python3
"""Logs what the kernel says about one Wi-Fi interface, and can act on it.

kernel_events.py INTERFACE [ON COMMAND]

Each line has the time the message was read. ON is `connect` or `leave`: at the
first such event COMMAND runs once, as an adapter withdrawing permission would.
"""

import json
import select
import socket
import struct
import subprocess
import sys
import threading
import time

import nl80211

WIFI = {19: "new-station", 20: "del-station", 37: "authenticate", 38: "associate", 39: "deauthenticate",
        40: "disassociate", 46: "connect", 47: "roam", 48: "disconnect", 125: "port-authorized"}
LEAVE = {"del-station", "deauthenticate", "disassociate", "disconnect", "carrier-lost"}
IFINDEX = 3
LINK, ADDRESS, ROUTE = 0x1, 0x10, 0x40
RUNNING = 0x40  # IFF_RUNNING
ROUTING = {20: "new-address", 21: "del-address", 24: "new-route", 25: "del-route"}


def messages(data):
    at = 0
    while at + 16 <= len(data):
        size, kind = struct.unpack_from("IH", data, at)
        yield kind, data[at + 16 : at + size]
        at += (size + 3) & ~3


def wifi_events(data, index):
    for _, body in messages(data):
        found = nl80211.attributes(body[4:])
        if found.get(IFINDEX) == struct.pack("I", index):
            yield WIFI.get(body[0], f"nl80211-{body[0]}")


class Link:
    """Turns link messages into carrier changes."""

    def __init__(self, index):
        self.index, self.running = index, True

    def events(self, data):
        for kind, body in messages(data):
            if kind == 16 and struct.unpack_from("i", body, 4)[0] == self.index:
                running = bool(struct.unpack_from("I", body, 8)[0] & RUNNING)
                if running != self.running:
                    self.running = running
                    yield "carrier" if running else "carrier-lost"
            elif kind in (20, 21) and struct.unpack_from("I", body, 4)[0] == self.index:
                yield ROUTING[kind]


def withdraw(command, event):
    subprocess.run(command, shell=True, check=True)
    print(json.dumps({"ts": time.time(), "event": "withdrawn", "on": event}), flush=True)


def main():
    name, *action = sys.argv[1:]
    index = socket.if_nametoindex(name)
    wifi, groups = nl80211.family(nl80211.connect())
    wireless = nl80211.connect()
    for group in ("mlme", "config"):
        wireless.setsockopt(270, nl80211.ADD_MEMBERSHIP, groups[group])
    routing = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0)
    routing.bind((0, LINK | ADDRESS | ROUTE))
    link = Link(index)
    print(json.dumps({"ts": time.time(), "event": "ready"}), flush=True)
    while True:
        # One pass handles both sockets, so the order between them is only as good as the times.
        for sock in select.select([wireless, routing], [], [])[0]:
            data = sock.recv(65536)
            now = time.time()
            for event in wifi_events(data, index) if sock is wireless else link.events(data):
                if action and (event in LEAVE if action[0] == "leave" else event == "connect"):
                    # On its own thread, so a slow withdrawal does not delay reading the next events.
                    threading.Thread(target=withdraw, args=(action[1], event)).start()
                    action = []
                print(json.dumps({"ts": now, "event": event}), flush=True)


if __name__ == "__main__":
    main()
