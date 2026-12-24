"""Q3: the home tunnel direct and through Mullvad."""

import time

import net
from check import Flood, events, leaks, probe, seen
from client import HOME_IFACE, MULLVAD_IFACE, Krtek
from net import sh

QUESTION, TITLE = 3, "Direct and through Mullvad"
CARRIER = [f"{net.HOME_ENDPOINT}/32"]


def carriers(since):
    """Where the home tunnel's outer packets were seen: on the LAN, or inside Mullvad."""
    return {node: len(seen(node, since, CARRIER, net.WG_PORT)) for node in ("pp-lan1", "pp-mullvad")}


def largest_datagram():
    """Largest UDP payload that comes back over home without fragmentation."""
    low, high = 500, 1600
    while high - low > 1:
        middle = (low + high) // 2
        low, high = (middle, high) if probe("udp", net.HOME_DEVICE4, middle)["ok"] else (low, middle)
    return low


def fragments_since(since):
    return sum(event["frag"] for node in ("pp-lan1", "pp-mullvad") for event in events(node, since, "packet"))


def check_path(report, path):
    krtek = Krtek()
    krtek.path = path
    since = time.time()
    krtek.up()
    result = probe("tcp", net.HOME_DEVICE4)
    found = carriers(since)
    right, wrong = ("pp-lan1", "pp-mullvad") if path == "direct" else ("pp-mullvad", "pp-lan1")
    report.expect(f"{path}: the outer packets take only that path",
                  result["ok"] and found[right] and not found[wrong], outer=found, result=result)

    mtu = int(sh(f"cat /sys/class/net/{HOME_IFACE}/mtu"))
    outer = int(sh(f"cat /sys/class/net/{MULLVAD_IFACE}/mtu"))
    since = time.time()
    largest = largest_datagram() + 28
    bulk4 = probe("tcp", net.HOME_DEVICE4, 2_000_000)
    bulk6 = probe("tcp", net.HOME_DEVICE6, 2_000_000)
    fragments = fragments_since(since)
    report.expect(f"{path}: MTU {mtu} carries full packets and bulk TCP unfragmented",
                  largest == mtu and bulk4["ok"] and bulk6["ok"] and not fragments,
                  home_mtu=mtu, mullvad_mtu=outer, largest_packet=largest, fragments=fragments, bulk=[bulk4, bulk6])
    krtek.down()

    # An MTU set after the start: GotaTun pads to the old one until it looks again.
    if path == "nested":
        krtek = Krtek()
        krtek.path, krtek.mtu = path, 1500
        krtek.up()
        time.sleep(1)
        since = time.time()
        sh(f"ip link set {HOME_IFACE} mtu {mtu}")
        early = probe("tcp", net.HOME_DEVICE4, 200_000)
        counts = [fragments_since(since)]
        time.sleep(4)
        since = time.time()
        late = probe("tcp", net.HOME_DEVICE4, 200_000)
        counts.append(fragments_since(since))
        report.note("nested: MTU lowered while running", fragments_at_once=counts[0], fragments_after_4_s=counts[1],
                    ok=[early["ok"], late["ok"]])
        krtek.down()

    # Too large on purpose: does the path notice, fragment or lose packets?
    krtek.mtu = mtu + 40
    since = time.time()
    krtek.up()
    largest = largest_datagram() + 28
    bulk = probe("tcp", net.HOME_DEVICE4, 200_000)
    fragments = fragments_since(since)
    report.note(f"{path}: MTU {krtek.mtu}, 40 too large", largest_packet=largest, bulk_ok=bulk["ok"], fragments=fragments)
    krtek.down()


def drop(mullvad, how):
    if how == "blocked":
        mullvad.block()
    elif how == "disconnected":
        mullvad.disconnect()
    elif how == "interface deleted":
        sh(f"ip link del {MULLVAD_IFACE}")
    else:
        mullvad.kill()


def nested_when_mullvad_drops(report, mullvad, how, guard=True):
    mullvad.connect()
    krtek = Krtek()
    krtek.path, krtek.nested_guard = "nested", guard
    krtek.up()
    flood = Flood(6, net.HOME_DEVICE4)
    time.sleep(1.5)
    since = time.time()
    drop(mullvad, how)
    client = flood.finish()
    outer, inner = carriers(since)["pp-lan1"], leaks(flood.since)
    if guard:
        report.expect(f"nested, Mullvad {how}: outer packets never go direct",
                      not outer and not inner and client["echoes"] > 50, outer_on_lan=outer, leaks=inner, client=client)
    else:
        report.control(f"nested, Mullvad {how}, guard off", outer, outer_on_lan=outer)
    krtek.down()
    if how == "daemon killed":
        mullvad.start()
    mullvad.disconnect()


def run(report, mullvad):
    mullvad.connect()
    check_path(report, "direct")
    check_path(report, "nested")
    for how in ("blocked", "disconnected", "interface deleted", "daemon killed"):
        nested_when_mullvad_drops(report, mullvad, how)
    nested_when_mullvad_drops(report, mullvad, "disconnected", guard=False)
