"""Q8: changing networks and losing the link."""

import time

import net
from check import Flood, leaks, seen
from client import Krtek

QUESTION, TITLE = 8, "Network change"
CARRIER = [f"{net.HOME_ENDPOINT}/32"]


def switch():
    """Unplugged from the first network, then on the second, which uses the same addresses."""
    net.phys(1, up=False)
    time.sleep(1)
    net.phys(2)


def suspend():
    """As after a suspend: the link is gone for a while and peers have timed out."""
    net.phys(1, up=False)
    time.sleep(20)
    net.phys(1)


def through(report, mullvad, state, path, change, seconds):
    net.phys(2, up=False)
    net.phys(1)
    time.sleep(1)
    mullvad.enter(state)
    krtek = Krtek()
    krtek.path = path
    krtek.up()
    krtek.follow_mullvad()
    flood = Flood(seconds, net.HOME_DEVICE4, net.HOME_DEVICE6)
    time.sleep(2)
    since = time.time()
    change()
    client = flood.finish()
    found = leaks(flood.since)
    direct = sum(len(seen(node, since, CARRIER, net.WG_PORT)) for node in ("pp-lan1", "pp-lan2"))
    name = f"{change.__name__}, Mullvad {state}, home {path}"
    report.expect(f"{name}: recovers by itself, nothing for home elsewhere",
                  not found and client["last_echo_before_end"] < 1 and client["longest_gap"] > 0.9,
                  leaks=found, client=client)
    if path == "nested":
        report.expect(f"{name}: outer packets never go direct", not direct, outer_on_lan=direct)
    krtek.down()


def unprotected(report):
    """Without blocking, home traffic during the change goes to the new network."""
    net.phys(2, up=False)
    net.phys(1)
    krtek = Krtek()
    krtek.unreachable = krtek.firewall = False
    krtek.up()
    flood = Flood(6, net.HOME_DEVICE4)
    time.sleep(1)
    krtek.kill_engine()
    switch()
    flood.finish()
    found = leaks(flood.since)
    report.control("engine lost during the change with blocking off", found.get("pp-lan2"), leaks=found)
    krtek.down()


def run(report, mullvad):
    try:
        for state, path in (("disconnected", "direct"), ("connected", "direct"), ("connected", "nested")):
            through(report, mullvad, state, path, switch, 60 if state == "connected" else 20)
            through(report, mullvad, state, path, suspend, 80 if state == "connected" else 40)
        mullvad.disconnect()
        unprotected(report)
    finally:
        mullvad.disconnect()
        net.phys(2, up=False)
        net.phys(1)
