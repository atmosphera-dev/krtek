"""Q14: the crate itself. Interference, forwarded traffic, the server inside a private range, and what is left."""

import re
import time

import native
import net
from check import Flood, events, family_name, leaks, probe, seen
from client import HOME_IFACE, Krtek, carrier_up
from net import sh
from q01_routing import rule_order

QUESTION, TITLE = 14, "The system layer: interference, forwarding, clearing"
HOMES = (net.HOME_DEVICE4, net.HOME_DEVICE6)
TABLE = native.TABLE
GUEST = "pp-guest"
ROUTES = f"ip -4 route show table {native.ROUTES}; ip -6 route show table {native.ROUTES}"


def system():
    """Everything the crate could change, as text."""
    return {
        "rules": sh("ip -4 rule; ip -6 rule"),
        "routes": re.sub(r" expires \d+sec", "", sh("ip -4 route show table all; ip -6 route show table all")),
        "ruleset": re.sub(r"packets \d+ bytes \d+", "", sh("nft list ruleset")),
    }


def clearing(report, mullvad):
    for state in ("disconnected", "connected", "error"):
        mullvad.enter(state)
        time.sleep(1)
        before = system()
        krtek = Krtek()
        krtek.wait_for_home = state != "error"
        krtek.up()
        during = system()
        krtek.down()
        after = system()
        report.expect(f"Mullvad {state}: rules, routes and firewall are as before after clear()",
                      after == before, differences=[name for name in before if before[name] != after[name]])
        report.control(f"Mullvad {state}: the comparison sees what the crate sets", all(before[name] != during[name] for name in before))
        krtek = Krtek()
        krtek.wait_for_home = state != "error"
        krtek.up()
        krtek.crash()
        krtek.kill_engine()
        left = native.leftovers()
        report.expect(f"Mullvad {state}: a crash leaves the blocks", left["table"] and left["rules"] and left["routes"], left=left)
        krtek.down()
        after = system()
        report.expect(f"Mullvad {state}: as before when another process clears after a crash",
                      after == before, differences=[name for name in before if before[name] != after[name]])


def rules_after_connect(report, mullvad):
    """S1, with nobody but the crate to put the rules back. The hook would leave no gap at all."""
    mullvad.disconnect()
    krtek = Krtek()
    krtek.up()
    krtek.follow_mullvad()
    flood = Flood(14, *HOMES)
    time.sleep(1)
    mullvad.connect()
    connected = rule_order()
    mullvad.cli("reconnect")
    time.sleep(1)
    mullvad.wait("connected")
    time.sleep(0.5)
    client, found = flood.finish(), leaks(flood.since)
    report.expect("Mullvad connects and reconnects: the crate's rule is first again, and nothing for home leaks",
                  connected[0] == rule_order()[0] == "krtek" and not found and client["last_echo_before_end"] < 1,
                  after_connect=connected, after_reconnect=rule_order(), leaks=found, client=client)
    krtek.crash()
    mullvad.cli("reconnect")
    time.sleep(1)
    mullvad.wait("connected")
    order = rule_order()
    report.control("without the crate Mullvad's rules stay in front", order[0] != "krtek", order=order)
    sh(f"nft delete table {TABLE}")
    since = time.time()
    for home in HOMES:
        probe("udp", home)
    report.control("and with its table gone too, home traffic enters Mullvad", leaks(since).get("pp-mullvad"), leaks=leaks(since))
    krtek.down()


def flush_rules():
    for family in ("-4", "-6"):
        for line in sh(f"ip {family} rule show").splitlines():
            if any(word in line for word in net.KRTEK_RULES):
                sh(f"ip {family} rule del priority {line.split(':')[0]}")


INTERFERENCE = {
    "the whole ruleset is flushed": lambda: sh("nft flush ruleset"),
    "the table is deleted": lambda: sh(f"nft delete table {TABLE}"),
    "a rule that accepts everything is put first": lambda: sh(f"nft insert rule {TABLE} output accept; nft insert rule {TABLE} leaving accept"),
    "the rules are deleted": flush_rules,
    "the routes are deleted": lambda: sh(f"ip -4 route flush table {native.ROUTES}; ip -6 route flush table {native.ROUTES}"),
    "a route to the LAN is added": lambda: sh(f"ip route add 192.168.50.0/24 via {net.LAN_GATEWAY} dev phys1 table {native.ROUTES} metric 1"),
}


def interference(report, mullvad):
    """While home is down, so that both layers have to hold and nothing hides behind the tunnel."""
    mullvad.disconnect()
    for name, interfere in INTERFERENCE.items():
        krtek = Krtek()
        krtek.up()
        krtek.kill_engine()
        time.sleep(0.5)
        right, routes, flood = sh(f"nft list table {TABLE}"), sh(ROUTES), Flood(4, *HOMES)
        time.sleep(1)
        management = sh("nft list table inet pp_management")
        krtek.system.statuses.clear()
        interfere()
        if name == "the whole ruleset is flushed":
            sh("nft -f -", stdin=management)  # The test network's own protection was in it.
        time.sleep(1)
        restored = {"table": sh(f"nft list table {TABLE}", check=False) == right, "rules": rule_order()[:1] == ["krtek"],
                    "routes": sh(ROUTES) == routes}
        client, found, told = flood.finish(), leaks(flood.since), [status for _, status in krtek.system.statuses]
        report.expect(f"{name}: put back, and nothing for home elsewhere", all(restored.values()) and not found and client["sent"] > 100,
                      restored=restored, leaks=found, client=client, status=told)
        if "route" not in name:
            report.expect(f"{name}: the status said so", any("NotApplied" in status for status in told)
                          and "NotApplied" not in told[-1], status=told)
        krtek.down()
    krtek = Krtek()
    krtek.up()
    krtek.crash()
    krtek.kill_engine()
    sh(f"nft delete table {TABLE}")
    flush_rules()
    since = time.time()
    for home in HOMES:
        probe("udp", home)
    report.control("without the crate nobody puts table and rules back, and home traffic leaks", leaks(since).get("pp-lan1"), leaks=leaks(since))
    krtek.down()


def guest(up=True):
    """A container on this machine: its traffic is forwarded."""
    sh(f"ip netns del {GUEST}", check=False)
    sh("ip link del guest0", check=False)
    sh("nft delete table inet pp_guest", check=False)
    sh(f"sysctl -qw net.ipv4.ip_forward={int(up)} net.ipv6.conf.all.forwarding={int(up)}")
    if not up:
        return
    sh(f"ip netns add {GUEST}")
    sh(f"ip link add guest0 type veth peer name eth0 netns {GUEST}")
    sh("ip addr add 172.30.0.1/24 dev guest0; ip -6 addr add fd72:30::1/64 dev guest0 nodad; ip link set guest0 up")
    net.ns(GUEST, "ip link set lo up")
    net.ns(GUEST, "ip addr add 172.30.0.2/24 dev eth0")
    net.ns(GUEST, "ip -6 addr add fd72:30::2/64 dev eth0 nodad")
    net.ns(GUEST, "ip link set eth0 up")
    net.ns(GUEST, "ip route add default via 172.30.0.1")
    net.ns(GUEST, "ip -6 route add default via fd72:30::1")


def masquerade(on):
    """As Docker and libvirt do it."""
    sh("nft delete table inet pp_guest", check=False)
    if on:
        sh("nft -f -", stdin="""
          table inet pp_guest {
            chain post {
              type nat hook postrouting priority srcnat; policy accept;
              ip saddr 172.30.0.0/24 oifname != "guest0" masquerade
              ip6 saddr fd72:30::/64 oifname != "guest0" masquerade
            }
          }""")


def from_guest():
    return [probe("tcp", home, prefix=f"ip netns exec {GUEST}") for home in HOMES]


def forwarding(report, mullvad):
    guest()
    try:
        for state in ("disconnected", "connected"):
            mullvad.enter(state)
            krtek = Krtek()
            krtek.up()
            masquerade(True)
            since, results = time.time(), from_guest()
            report.expect(f"Mullvad {state}: a container reaches home, from the address home gave out",
                          [result.get("saw") for result in results] == net.HOME_CLIENT and not leaks(since), results=results, leaks=leaks(since))
            masquerade(False)
            since = time.time()
            from_guest()
            strange = sorted({packet["src"] for packet in seen("pp-home", since, HOMES)})
            report.expect(f"Mullvad {state}: home never sees a container's own address", not strange, addresses=strange)
            masquerade(True)
            krtek.kill_engine()
            since, results = time.time(), from_guest()
            report.expect(f"Mullvad {state}, home down: nothing of the container's for home elsewhere",
                          not leaks(since) and not any(result["ok"] for result in results), leaks=leaks(since), results=results)
            krtek.crash()
            for family in ("-4", "-6"):
                sh(f"ip {family} route flush table {native.ROUTES}")
            since = time.time()
            from_guest()
            report.expect(f"Mullvad {state}, home down, routes gone: the firewall alone stops the container", not leaks(since), leaks=leaks(since))
            sh(f"nft delete table {TABLE}")
            since = time.time()
            from_guest()
            where = "pp-lan1" if state == "disconnected" else "pp-mullvad"
            report.control(f"Mullvad {state}, home down, blocking off: the container's traffic leaks", leaks(since).get(where), leaks=leaks(since))
            krtek.down()
        mullvad.disconnect()
        krtek = Krtek()
        krtek.up()
        krtek.crash()
        sh(f"nft delete table {TABLE}")
        masquerade(False)
        since = time.time()
        from_guest()
        strange = sorted({packet["src"] for packet in seen("pp-home", since, HOMES)})
        report.control("sources not checked: home sees the container's own address", strange, addresses=strange)
        krtek.down()
    finally:
        guest(up=False)


def server_in_a_private_range(report, mullvad):
    """At home the server's name may lead to a private address, or a range may simply be wide."""
    server, server6 = ["198.51.100.16/28"], ["2001:db8:b::/64"]
    for path in ("direct", "nested"):
        mullvad.enter("connected")
        for endpoint in (net.HOME_ENDPOINT, net.HOME_ENDPOINT6):
            krtek = Krtek()
            krtek.path, krtek.endpoint = path, endpoint
            krtek.ranges4, krtek.ranges6 = [*net.HOME_RANGES4, *server], [*net.HOME_RANGES6, *server6]
            krtek.up()
            since, results = time.time(), [probe("tcp", home) for home in HOMES]
            for address in (net.HOME_ENDPOINT, net.HOME_ENDPOINT6):
                probe("udp", address)
            outside = {node: len([packet for packet in seen(node, since, [net.HOME_ENDPOINT, net.HOME_ENDPOINT6]) if packet["dport"] != net.WG_PORT])
                       for node in ("pp-lan1", "pp-mullvad", "pp-inet")}
            report.expect(f"{path}, server over {family_name(endpoint)} inside a private range: home works, other packets to it stay private",
                          [result.get("node") for result in results] == ["pp-home"] * 2 and not any(outside.values()), results=results, outside=outside)
            krtek.down()


def reverse_path(report, mullvad):
    names = ("net.ipv4.conf.all.rp_filter", "net.ipv4.conf.phys1.rp_filter", "net.ipv4.conf.all.src_valid_mark")
    saved = {name: sh(f"sysctl -n {name}") for name in names}
    results = {}
    try:
        mullvad.enter("connected")
        for marked in (True, False):
            for name, value in zip(names, (1, 1, 0)):
                sh(f"sysctl -qw {name}={value}")
            krtek = Krtek()
            krtek.mark_replies, krtek.wait_for_home = marked, False
            krtek.up()
            time.sleep(6)
            results[marked] = carrier_up()
            krtek.down()
    finally:
        for name, value in saved.items():
            sh(f"sysctl -qw {name}={value}")
    report.expect("strict reverse path, Mullvad connected: home works directly", results[True])
    report.control("the same without marked replies: home does not work", not results[False])


def announcements(report, mullvad):
    """Finding 12. systemd-resolved asks every interface that can do multicast."""
    mullvad.disconnect()

    def asked(since):
        sh("resolvectl query --cache=no some-device-name some-device.local", check=False)
        time.sleep(1)
        return [event["dst"] for event in events("pp-home", since, "packet") if event["dport"] in (5353, 5355) and not event["out"]]

    krtek = Krtek()
    krtek.up()
    since = time.time()
    found, link = asked(since), sh(f"resolvectl status {HOME_IFACE}", check=False)
    report.expect("no name is announced or asked for on the home tunnel", not found, packets=len(found), link=link.splitlines())
    krtek.crash()
    sh(f"nft delete table {TABLE}")
    sh(f"ip link set {HOME_IFACE} multicast on")
    for protocol in ("llmnr", "mdns"):
        sh(f"resolvectl {protocol} {HOME_IFACE} yes", check=False)
    since = time.time()
    found = asked(since)
    report.control("with multicast on and the table gone they are", found, packets=len(found))
    krtek.down()


def boot_block(report, mullvad):
    mullvad.disconnect()
    ranges = " ".join([*net.HOME_RANGES4, *net.HOME_RANGES6])
    since = time.time()
    for home in HOMES:
        probe("udp", home)
    report.control("before the boot block home traffic goes to the plain network", leaks(since).get("pp-lan1"), leaks=leaks(since))
    sh(f"{native.PROGRAM} boot-block {ranges}")
    since, results = time.time(), [probe(kind, home) for home in HOMES for kind in ("udp", "tcp")]
    web = [probe("tcp", address)["ok"] for address in (net.WEB4, net.WEB6)]
    report.expect("the boot block alone stops it, and nothing else", not leaks(since) and all(web), leaks=leaks(since), web=web, results=results)
    krtek, flood = Krtek(), Flood(5, *HOMES)
    krtek.up()
    client = flood.finish()
    report.expect("the first plan takes over from it without a gap", not leaks(flood.since) and client["last_echo_before_end"] < 1,
                  leaks=leaks(flood.since), client=client)
    krtek.down()


def run(report, mullvad):
    if not native.ENABLED:
        report.unsupported("the crate is only used with PP_SYSTEM=native")
        return
    try:
        boot_block(report, mullvad)
        clearing(report, mullvad)
        rules_after_connect(report, mullvad)
        interference(report, mullvad)
        forwarding(report, mullvad)
        server_in_a_private_range(report, mullvad)
        reverse_path(report, mullvad)
        announcements(report, mullvad)
    finally:
        mullvad.disconnect()
