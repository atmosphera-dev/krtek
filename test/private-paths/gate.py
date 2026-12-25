#!/usr/bin/env python3
"""Ties the Local permission on one Wi-Fi interface to one confirmed association.

gate.py INTERFACE JSON

JSON: {"ssid": ..., "access_points": [...], "ranges": [IPv4, IPv6], "late": SECONDS,
       "learn": "checked" or "always", "close": true, "kernel": false, "deaf": false}

It closes on any sign of a change, from either kernel source, and opens only after the
name, the access point and its knowledge of the key are confirmed. Hardware addresses
are learned from nothing for every association, and only while it is still the same one.
`late` delays every reaction to events, but not the learning, to show what depends on
being on time. `deaf` hears nothing at all once open, as if the kernel never reported the
change. `learn: always` and `close: false` are the weaker variants to compare with.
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
from kernel_events import ADDRESS, LINK, Link, messages, wifi_events

NEIGHBOR = 0x4
NEW_NEIGHBOR = 28
NEIGHBOR_ADDRESS, NEIGHBOR_HARDWARE = 1, 2
MAPS = "/sys/fs/bpf/pp/maps"
LEAVE = {"del-station", "deauthenticate", "disassociate", "disconnect", "carrier-lost", "authenticate", "associate", "roam"}
ARRIVE = {"connect", "roam", "carrier", "new-station", "associate", "port-authorized", "start"}


def say(event, **detail):
    print(json.dumps({"ts": time.time(), "event": event, **detail}), flush=True)


def nft(commands):
    return subprocess.run(["nft", "-f", "-"], input=commands, text=True, capture_output=True, check=False).returncode == 0


def confirmed(association, ssid, plan):
    """Is this the network the permission is for? A copy of name, address and key passes."""
    return bool(association) and ssid == plan["ssid"] and association[0] in plan["access_points"]


class Gate:
    def __init__(self, device, plan):
        self.device, self.plan, self.index = device, plan, socket.if_nametoindex(device)
        self.sock = nl80211.connect()
        self.family, _ = nl80211.family(self.sock)
        self.lock = threading.RLock()
        self.current = None  # the association the permission belongs to
        self.known = set()

    def association(self):
        with self.lock:
            return nl80211.association(self.sock, self.family, self.index)

    def ssid(self):
        with self.lock:
            return nl80211.names(self.sock, self.family).get(self.device)

    def start_counting(self):
        """The kernel program counts from the first change on. `noexist`: never undo a count."""
        key = " ".join(str(byte) for byte in struct.pack("I", self.index))
        subprocess.run(f"bpftool map update pinned {MAPS}/generation key {key} value 1 0 0 0 0 0 0 0 noexist",
                       shell=True, capture_output=True, check=False)

    def generation(self):
        """The kernel program's count of changes, see closer.bpf.c."""
        key = " ".join(str(byte) for byte in struct.pack("I", self.index))
        done = subprocess.run(f"bpftool -j map lookup pinned {MAPS}/generation key {key}", shell=True, text=True, capture_output=True, check=False)
        return json.loads(done.stdout).get("value") if done.returncode == 0 else None

    def allow_generation(self, generation):
        key = " ".join(str(byte) for byte in struct.pack("I", self.index))
        subprocess.run(f"bpftool map update pinned {MAPS}/allowed key {key} value {' '.join(generation)}", shell=True, check=True)

    def close(self, reason):
        with self.lock:
            self.current = None
            self.known.clear()
            nft("flush chain inet krtek-private local\nflush set netdev krtek known\n")
            # Also drops what passed the firewall and still waits for a hardware address.
            subprocess.run(["ip", "neigh", "flush", "dev", self.device], check=False, capture_output=True)
        say("closed", reason=reason)

    def try_open(self):
        with self.lock:
            generation = self.generation() if self.plan["kernel"] else None
            found = self.association()
            if found and found == self.current:
                # Still the confirmed one. The kernel may have counted a step that led to it.
                if self.plan["kernel"] and generation:
                    self.allow_generation(generation)
                return
            if not confirmed(found, self.ssid(), self.plan):
                return
            self.close("another association")
            self.current = found
            rules = "".join(
                f"add rule inet krtek-private local oif {self.index} {'ip6' if ':' in prefix else 'ip'} daddr {prefix} accept\n"
                for prefix in self.plan["ranges"])
            nft(rules)
            if self.association() != found:
                self.close("changed while opening")
                return
            if self.plan["kernel"] and generation:
                self.allow_generation(generation)
        say("open", access_point=found[0])

    def learn(self, address, hardware):
        """Trust a device's hardware address only if it was heard within the confirmed association."""
        if self.plan["learn"] == "checked":
            with self.lock:
                if not self.current or self.association() != self.current:
                    return
                self.add(hardware)
                if self.association() != self.current:
                    self.close("changed while learning")
        else:
            self.add(hardware)

    def add(self, hardware):
        if hardware not in self.known and nft(f"add element netdev krtek known {{ {hardware} }}\n"):
            self.known.add(hardware)
            say("learned", hardware=hardware)

    def follow_neighbors(self):
        sock = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0)
        sock.bind((0, NEIGHBOR))
        while True:
            for kind, body in messages(sock.recv(65536)):
                if kind != NEW_NEIGHBOR or struct.unpack_from("i", body, 4)[0] != self.index:
                    continue
                found = nl80211.attributes(body[12:])
                if len(found.get(NEIGHBOR_HARDWARE, b"")) == 6:
                    self.learn(found[NEIGHBOR_ADDRESS], found[NEIGHBOR_HARDWARE].hex(":"))

    def react(self, event):
        time.sleep(self.plan["late"])
        if self.plan["close"] and event in LEAVE and (self.current or self.plan["learn"] == "always"):
            self.close(event)
        if event in ARRIVE and self.plan["learn"] == "checked":
            # The key is checked a little after the association.
            for _ in range(1 if event == "start" else 50):
                self.try_open()
                if self.current:
                    return
                time.sleep(0.02)

    def run(self):
        _, groups = nl80211.family(nl80211.connect())
        wireless = nl80211.connect()
        for group in ("mlme", "config"):
            wireless.setsockopt(270, nl80211.ADD_MEMBERSHIP, groups[group])
        routing = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, 0)
        routing.bind((0, LINK | ADDRESS))
        link = Link(self.index)
        threading.Thread(target=self.follow_neighbors, daemon=True).start()
        if self.plan["learn"] == "always":
            # The weaker variant also trusts what is there when it starts.
            for line in subprocess.run(["ip", "neigh", "show", "dev", self.device], text=True, capture_output=True, check=False).stdout.splitlines():
                if "lladdr" in line:
                    self.add(line.split("lladdr ")[1].split()[0])
        if self.plan["kernel"]:
            self.start_counting()
        self.react("start")
        say("ready")
        while self.plan["deaf"] and self.current:
            time.sleep(1)
        while True:
            ready = select.select([wireless, routing], [], [], 0.5)[0]
            if not ready and self.plan["learn"] == "checked":
                threading.Thread(target=self.react, args=("start",), daemon=True).start()
            for sock in ready:
                data = sock.recv(65536)
                for event in wifi_events(data, self.index) if sock is wireless else link.events(data):
                    # Closing does not wait for an opening that is still trying.
                    threading.Thread(target=self.react, args=(event,), daemon=True).start()


if __name__ == "__main__":
    Gate(sys.argv[1], json.loads(sys.argv[2])).run()
