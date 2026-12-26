"""Lets the crate `krtek-native-paths` do the system part of `client.Krtek`.

Its example program takes plans as JSON. The one thing that is not the crate's is the hook in
Mullvad's firewall: `openings.py` stands in for it, and `System.follow_mullvad` puts the openings
back when Mullvad replaces its table. The routing rules get no help.
"""

import ipaddress
import itertools
import json
import os
import pathlib
import queue
import re
import subprocess
import threading
import time

import net
from net import sh

ENABLED = os.environ.get("PP_SYSTEM") == "native"
PROGRAM = pathlib.Path(os.environ.get("PP_BIN", "/home/tester/work/bin")) / "native-paths"
HOOK = pathlib.Path(__file__).resolve().parent / "openings.py"
OPENINGS = net.STATE / "openings.json"
DIRECT_MARK = 0x6B76
TABLE, ROUTES = "inet krtek-private", net.KRTEK_TABLES[0]
MULLVAD_IFACE = "wg0-mullvad"
REVISIONS = itertools.count(1)
RUNNING = set()  # Whoever still runs would put back what a cleanup removes.


def can_do(krtek):
    """Local rules, DNS and excluded apps come with a later step. The stand-in still does those."""
    later = (krtek.local, krtek.local_ranges, krtek.resolvers, krtek.advertised, krtek.forwarder_upstream,
             krtek.skip_excluded, krtek.mark_excluded, krtek.rule_skips_mark, krtek.skip_openings)
    whole = krtek.block_before_reroute and krtek.block_after_reroute
    return ENABLED and whole and not any(later) and krtek.openings == "rules" and krtek.other_dns == "leave"


def cut_out(ranges, reserved):
    """The ranges without Mullvad's own addresses, as the core gives them to the crate."""
    left = [ipaddress.ip_network(prefix) for prefix in ranges]
    for hole in map(ipaddress.ip_network, reserved):
        pieces = []
        for prefix in left:
            if prefix.version != hole.version or not prefix.overlaps(hole):
                pieces.append(prefix)
            elif hole != prefix and hole.subnet_of(prefix):
                pieces += prefix.address_exclude(hole)
        left = pieces
    return [str(prefix) for prefix in left]


def mullvad_state(table):
    """From its firewall table: "off", "blocked", or the interface it is connected with."""
    if not table:
        return "off"
    return MULLVAD_IFACE if re.search(rf'^\s*oif "{MULLVAD_IFACE}" .*accept$', table, re.MULTILINE) else "blocked"


def mullvad_table():
    return sh("nft list table inet mullvad", check=False)


def plan(krtek, state):
    endpoint = f"[{krtek.endpoint}]" if ":" in krtek.endpoint else krtek.endpoint
    return {
        "revision": next(REVISIONS),
        "paths": [[prefix, "wireguard"] for prefix in cut_out([*krtek.ranges4, *krtek.ranges6], krtek.reserved)],
        "tunnel": {
            "interface": "krtek-wg", "addresses": net.HOME_CLIENT, "mtu": krtek.home_mtu(),
            "through_mullvad": krtek.path == "nested", "endpoint": f"{endpoint}:{net.WG_PORT}",
        },
        "mullvad": state,
    }


class System:
    """The crate, in a process of its own."""

    def __init__(self):
        self.last_words = net.LOGS / "native-paths.stderr"
        with open(self.last_words, "w", encoding="utf-8") as errors:
            self.process = subprocess.Popen(
                [PROGRAM, "serve", HOOK], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors, text=True)
        self.answers, self.statuses = queue.Queue(), []
        self.lock, self.state = threading.RLock(), None
        threading.Thread(target=self._read, daemon=True).start()
        RUNNING.add(self)

    def _read(self):
        for line in self.process.stdout:
            message = json.loads(line)
            if "status" in message:
                self.statuses.append((time.time(), message["status"]))
            else:
                self.answers.put(message["done"])

    def order(self, **order):
        with self.lock:
            self.process.stdin.write(json.dumps(order) + "\n")
            self.process.stdin.flush()
            error = self._answer()
        if error:
            raise RuntimeError(f"the crate: {error}")

    def _answer(self):
        """A program that ended and one that is stuck are different faults. On a busy host the
        start of `openings.py` alone has taken 16 seconds, so there is a lot of time."""
        for _ in range(1200):
            try:
                return self.answers.get(timeout=0.1)
            except queue.Empty:
                if self.process.poll() is not None and self.answers.empty():
                    raise RuntimeError(f"the crate's program ended with {self.process.returncode}: {self.last_words.read_text()}") from None
        raise RuntimeError(f"the crate does not answer: {self.waits_for()}")

    def waits_for(self):
        """Where the process and its helper are stuck."""
        found = {}
        for pid in [str(self.process.pid), *sh(f"pgrep -P {self.process.pid}", check=False).split()]:
            for name in ("comm", "syscall", "wchan", "stack"):
                found[f"{pid} {name}"] = sh(f"cat /proc/{pid}/{name}", check=False)
        found["user stack"] = sh(f"timeout 20 gdb -p {self.process.pid} -batch -ex 'thread apply all bt 40'", check=False)[-6000:]
        found["netlink sockets"] = sh(f"ss -f netlink -anp | grep {self.process.pid}", check=False)
        return found

    def restrict(self, krtek):
        self.state = mullvad_state(mullvad_table())
        self.order(restrict=plan(krtek, self.state))

    def apply(self, krtek):
        self.state = mullvad_state(mullvad_table())
        self.order(apply=plan(krtek, self.state))

    def follow_mullvad(self, krtek):
        """What the daemon would do: a new plan for a new state of Mullvad, and the hook's work."""
        table = mullvad_table()
        with self.lock:
            if mullvad_state(table) != self.state:
                self.restrict(krtek)
                self.apply(krtek)
            elif table and 'comment "krtek' not in table:
                sh(f"{HOOK} '{OPENINGS.read_text()}'")

    def wait_until_ready(self):
        """Home may answer over IPv4 before the interface has its IPv6 address."""
        for _ in range(100):
            if self.statuses and "tunnel_ready: true" in self.statuses[-1][1]:
                return
            time.sleep(0.05)
        raise RuntimeError(f"the crate never said that the tunnel is ready: {self.statuses[-3:]}")

    def kill(self):
        with self.lock:
            self.process.kill()
            self.process.wait()
        RUNNING.discard(self)


def switch_off(krtek):
    """For controls: without these protections of the crate, and without the crate, which would
    put them back."""
    table = krtek.firewall and krtek.nested_guard and krtek.check_source
    if table and krtek.unreachable and krtek.mark_replies:
        return
    if krtek.wait_for_home:
        krtek.system.wait_until_ready()
    krtek.crash()
    if not table:
        sh(f"nft delete table {TABLE}")
    elif not krtek.mark_replies:
        sh(f"nft flush chain {TABLE} arriving")
    if not krtek.unreachable:
        for family in ("-4", "-6"):
            sh(f"ip {family} route flush table {ROUTES} type unreachable")


def leftovers():
    """Anything of the crate's that is on the system."""
    rules = sh("ip -4 rule; ip -6 rule").splitlines()
    return {
        "rules": [line for line in rules if any(word in line for word in net.KRTEK_RULES)],
        "routes": sh(f"ip -4 route show table {ROUTES}; ip -6 route show table {ROUTES}", check=False).splitlines(),
        "table": TABLE in sh("nft list tables"),
        "openings": 'comment "krtek' in mullvad_table(),
    }


def clear(krtek):
    """End it the clean way, or clean up after it when it was killed."""
    if krtek.system:
        krtek.system.order(clear=None)
        krtek.system.kill()
        krtek.system = None
    else:
        for system in list(RUNNING):
            system.kill()
        sh(f"{PROGRAM} clear")
        sh(f"{HOOK} '{{\"interface\": null, \"carrier\": null}}'")
    left = leftovers()
    if any(left.values()):
        raise RuntimeError(f"the crate left something behind: {left}")
