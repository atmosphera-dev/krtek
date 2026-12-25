"""Q5: Local rules by interface and range, with Mullvad's local sharing off."""

import time

import native
import net
from check import family_name, probe, queries, received, seen, token
from client import DNS_DIRECT_MARK, Krtek
from net import sh

QUESTION, TITLE = 5, "Local rules by interface and range"
# Per family: a range that holds the device but not its neighbor, and the whole network.
ALLOWED = ["192.168.1.16/29", "fd01:0:1::20/124"]
WHOLE_LAN = ["192.168.1.0/24", "fd01:0:1::/64"]
FAMILIES = (
    (net.LAN_DEVICE, net.LAN_NEIGHBOR, net.LAN_GATEWAY, net.WEB4),
    (net.LAN_DEVICE6, net.LAN_NEIGHBOR6, net.LAN_GATEWAY6, net.WEB6),
)


def plan(ranges, iface="phys1"):
    krtek = Krtek()
    krtek.local = [(iface, prefix) for prefix in ranges]
    krtek.local_ranges = list(ranges)
    return krtek


def move_to(number):
    net.phys(3 - number, up=False)
    net.phys(number)
    time.sleep(1)


def marked_dns(server):
    """Whether the forwarder's own query, marked as it would be, arrives at this network's DNS."""
    name, since = f"{token('dns')}.example.test".lower(), time.time()
    sh(f"python3 {net.HERE}/probe.py dns {server} {name} {DNS_DIRECT_MARK}", check=False)
    return any(asked.startswith("pp-lan") for asked in queries(name, since))


def on_own_network(report):
    for ranges, neighbor_blocked in ((ALLOWED, True), (WHOLE_LAN, False)):
        krtek = plan(ranges)
        krtek.up()
        for device, neighbor, _, _ in FAMILIES:
            allowed, other = probe("tcp", device), probe("udp", neighbor)
            reached = received("pp-lan1", other["token"])
            if neighbor_blocked:
                report.expect(f"{family_name(device)}: the allowed device answers, its neighbor gets nothing",
                              allowed.get("node") == "pp-lan1" and not reached, allowed=allowed, neighbor=other)
            else:
                report.control(f"{family_name(device)}: with the whole network allowed the neighbor is reached", reached, result=other)
        krtek.down()


def on_other_network(report, state):
    """The same range on another network: its devices stay blocked, the network still has to work.

    Mullvad's local sharing is on, so that only Krtek can be the one that blocks.
    """
    krtek = plan(WHOLE_LAN)
    krtek.resolvers = [net.LAN_GATEWAY, net.LAN_GATEWAY6]
    krtek.up()
    for device, _, gateway, web in FAMILIES:
        name = f"{family_name(device)}, other network, Mullvad {state}"
        since = time.time()
        result = probe("udp", device)
        report.expect(f"{name}: the rule's range is blocked", not seen("pp-lan2", since, [device]), result=result)
        result = probe("tcp", web)
        report.expect(f"{name}: the gateway still carries traffic", result["ok"], result=result)
        if state == "disconnected":
            report.expect(f"{name}: the forwarder's marked query reaches the network's DNS", marked_dns(gateway))
            since, asked = time.time(), f"{token('dns')}.example.test".lower()
            sh(f"dig +time=1 +tries=1 +short {asked} @{gateway}", check=False)
            report.note(f"{name}: an app and the gateway itself", login_page_reached=probe("tcp", gateway)["ok"],
                        dns_asked=queries(asked, since))
    krtek.firewall = False
    sh("nft delete table inet krtek-private")
    for device, _, _, _ in FAMILIES:
        result = probe("udp", device)
        report.control(f"{family_name(device)}, other network, Mullvad {state}, blocking off",
                       received("pp-lan2", result["token"]), result=result)
    krtek.down()


def home_range_on_this_network(report, state):
    """The cafe uses the home range itself: home wins, but the gateway must still work."""
    krtek = Krtek()
    krtek.ranges4, krtek.ranges6 = [WHOLE_LAN[0], *net.HOME_RANGES4], [WHOLE_LAN[1], *net.HOME_RANGES6]
    krtek.up()
    if krtek.used_crate:
        for device, _, _, web in FAMILIES:
            since = time.time()
            local, page = probe("udp", device), probe("tcp", web)
            report.expect(f"{family_name(device)}, Mullvad {state}, home range equals this network: its devices are not contacted locally, the web works",
                          not seen("pp-lan2", since, [device]) and page["ok"], device=local, web=page)
        krtek.crash()
        sh(f"nft delete table {native.TABLE}")
        for family in ("-4", "-6"):
            sh(f"ip {family} route flush table {native.ROUTES}")
        for device, _, _, _ in FAMILIES:
            result = probe("udp", device)
            report.control(f"{family_name(device)}, Mullvad {state}, home range equals this network, blocking off",
                           received("pp-lan2", result["token"]), result=result)
        krtek.down()
        return
    for resolvers in ([], [net.LAN_GATEWAY, net.LAN_GATEWAY6]):
        krtek.resolvers = resolvers
        krtek.refresh()
        for device, _, gateway, web in FAMILIES:
            name = f"{family_name(device)}, home range equals this network"
            if not resolvers:
                report.note(f"{name}: marked DNS without an opening in Krtek's table", arrives=marked_dns(gateway))
                continue
            since = time.time()
            local, page = probe("udp", device), probe("tcp", web)
            report.expect(f"{name}: its devices are not contacted locally, the web and marked DNS work",
                          not seen("pp-lan2", since, [device]) and page["ok"] and marked_dns(gateway), device=local, web=page)
    krtek.down()


def run(report, mullvad):
    mullvad.connect()
    on_own_network(report)
    try:
        move_to(2)
        mullvad.wait("connected")
        mullvad.cli("lan set allow")
        on_other_network(report, "connected")
        mullvad.cli("lan set block")
        mullvad.disconnect()
        on_other_network(report, "disconnected")
        for state in ("disconnected", "connected") if native.ENABLED else ("disconnected",):
            mullvad.enter(state)
            mullvad.cli("lan set allow")  # Or Mullvad would block this network itself.
            home_range_on_this_network(report, state)
    finally:
        mullvad.cli("lan set block")
        move_to(1)
        mullvad.disconnect()
