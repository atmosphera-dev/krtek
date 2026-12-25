"""Q1: the home tunnel's own routing table and rule, ahead of Mullvad's."""

import time

import net
from check import leaks, probe, seen
from client import KRTEK_TABLE, MULLVAD_TABLE, Krtek, carrier_up, wait_for
from net import sh

QUESTION, TITLE = 1, "Home routing table ahead of Mullvad's"
TARGETS = (net.HOME_DEVICE4, net.HOME_DEVICE6)


def reaches_home(report, name):
    since = time.time()
    for address in TARGETS:
        for kind in ("udp", "tcp"):
            result = probe(kind, address)
            source = net.HOME_CLIENT[":" in address]
            report.expect(f"{name}: {kind} {address} arrives at home from {source}",
                          result.get("node") == "pp-home" and result.get("saw") == source, result=result)
    report.expect(f"{name}: nothing for home elsewhere", not leaks(since), leaks=leaks(since))


def rule_order():
    names = {str(KRTEK_TABLE): "krtek", str(MULLVAD_TABLE): "mullvad"}
    order = []
    for line in sh("ip -4 rule show").splitlines():
        if any(mark in line for mark in net.KRTEK_MARK_RULES):
            continue  # Krtek's own outer packets, one of them into Mullvad's table.
        if "suppress_prefixlength" in line:
            order.append("mullvad-main-without-default")
        else:
            order += [name for table, name in names.items() if f"lookup {table}" in line]
    return order


def order_without_help(report, mullvad):
    """Krtek's rule exists first, then Mullvad connects and nobody corrects the order."""
    krtek = Krtek()
    krtek.up()
    mullvad.connect()
    krtek.apply_openings()
    order = rule_order()
    report.note("order after Mullvad connects with Krtek's rule already present", order=order)
    since = time.time()
    krtek.firewall = False
    sh("nft delete table inet krtek-private")
    result = probe("udp", net.HOME_DEVICE4)
    report.control("with Mullvad's rules ahead and Krtek's table off, home traffic enters Mullvad",
                   leaks(since).get("pp-mullvad"), leaks=leaks(since), result=result)
    krtek.firewall = True
    krtek.apply_firewall()
    since = time.time()
    result = probe("udp", net.HOME_DEVICE4)
    report.expect("with Mullvad's rules ahead, Krtek's table stops home traffic from entering Mullvad",
                  not leaks(since) and not result["ok"], leaks=leaks(since), result=result)
    krtek.apply_rules()
    report.expect("adding Krtek's rule again puts it first", rule_order()[0] == "krtek", order=rule_order())
    for follows in (False, True):
        if follows:
            krtek.follow_mullvad()
        mullvad.cli("reconnect")
        time.sleep(1)
        mullvad.wait("connected")
        time.sleep(1)
        name = "re-added from outside" if follows else "left alone"
        report.note(f"order after Mullvad reconnects, Krtek's rule was first and is {name}", order=rule_order())
    report.expect("a rule re-added after the reconnect is first again", rule_order()[0] == "krtek", order=rule_order())
    krtek.down()
    mullvad.disconnect()


def fixed_low_priority(report, mullvad):
    """Priority 1 looks like a permanent first place. See what it does to Mullvad's own order."""
    sh(f"ip -4 rule add priority 1 table {KRTEK_TABLE}")
    mullvad.connect()
    order = rule_order()
    report.note("order with Krtek's rule fixed at priority 1", order=order,
                mullvad_order_intact=order.index("mullvad-main-without-default") < order.index("mullvad"))
    sh(f"ip -4 rule del priority 1 table {KRTEK_TABLE}")
    mullvad.disconnect()


def reverse_path(report, mullvad):
    """The home server's replies arrive on the physical link, but unmarked they route into Mullvad."""
    names = ("net.ipv4.conf.all.rp_filter", "net.ipv4.conf.phys1.rp_filter", "net.ipv4.conf.all.src_valid_mark")
    saved = {name: sh(f"sysctl -n {name}") for name in names}
    report.note("system defaults", **saved)
    results = {}
    try:
        for strict, vmark, marked in ((1, 1, True), (1, 0, True), (1, 1, False), (2, 0, False)):
            krtek = Krtek()
            krtek.mark_replies, krtek.wait_for_home = marked, False
            mullvad.connect()
            for name, value in zip(names, (strict, strict, vmark)):
                sh(f"sysctl -qw {name}={value}")
            krtek.up()
            time.sleep(3)
            results[f"rp_filter={strict} src_valid_mark={vmark} replies_marked={marked}"] = carrier_up()
            krtek.down()
            mullvad.disconnect()
    finally:
        for name, value in saved.items():
            sh(f"sysctl -qw {name}={value}")
    report.note("home works with Mullvad connected", **results)
    report.expect("strict reverse path works with src_valid_mark and marked replies",
                  results["rp_filter=1 src_valid_mark=1 replies_marked=True"])
    report.control("strict reverse path without the mark breaks the tunnel",
                   not results["rp_filter=1 src_valid_mark=1 replies_marked=False"])


def mullvads_own_addresses(report, mullvad):
    """A home range that covers Mullvad's gateway and SOCKS proxies."""
    gateway, proxy = net.MULLVAD_GW4, "10.124.0.5"
    outcomes = {}
    for reserved in ([], [f"{gateway}/32", "10.124.0.0/23"]):
        mullvad.connect()
        krtek = Krtek()
        krtek.ranges4 = [*net.HOME_RANGES4, "10.64.0.0/16", "10.124.0.0/16"]
        krtek.reserved = reserved
        krtek.up()
        since = time.time()
        reached = probe("tcp", gateway)
        probe("udp", proxy)
        neighbor = probe("udp", "10.64.0.99")
        outcomes["reserved" if reserved else "not reserved"] = {
            "gateway answers": reached.get("node") == "pp-mullvad",
            "proxy packets into Mullvad": len(seen("pp-mullvad", since, [f"{proxy}/32"])),
            "neighbor packets into Mullvad": len(seen("pp-mullvad", since, ["10.64.0.99/32"])),
            "neighbor packets at home": len(seen("pp-home", since, ["10.64.0.99/32"])),
        }
        time.sleep(5)
        outcomes["reserved" if reserved else "not reserved"]["Mullvad 5 s later"] = mullvad.state()
        krtek.down()
        mullvad.disconnect()
    report.note("home range over Mullvad's own addresses, without an exception", **outcomes["not reserved"])
    kept = outcomes["reserved"]
    report.expect("with the exception Mullvad keeps its gateway and proxies, the rest of the range goes home",
                  kept["gateway answers"] and kept["proxy packets into Mullvad"] and kept["neighbor packets at home"]
                  and not kept["neighbor packets into Mullvad"], **kept)


def run(report, mullvad):
    order_without_help(report, mullvad)
    fixed_low_priority(report, mullvad)
    reverse_path(report, mullvad)
    mullvads_own_addresses(report, mullvad)
    krtek = Krtek()
    krtek.up()
    krtek.follow_mullvad()
    try:
        for state in ("disconnected", "connected", "error"):
            mullvad.enter(state)
            wait_for(lambda: all(krtek.in_step()), 5, "Krtek to follow")
            reaches_home(report, f"Mullvad {state}")
        web = probe("tcp", net.WEB4)
        report.expect("in the error state the web stays blocked", not web["ok"], result=web)
    finally:
        krtek.down()
        mullvad.disconnect()
