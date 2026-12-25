"""Q13: traffic while a plan starts, changes, crashes and starts again."""

import time

import native
import net
from check import Flood, Stream, Wire, asked_since, family_name, leaks, probe, seen, token
from client import Krtek, forget_dns_profiles
from net import sh
from q03_paths import carriers
from q06_dns import set_plan, start_forwarder, with_dns
from q09_exclusion import EXCLUDE

QUESTION, TITLE = 13, "Start, change, crash and open connections"
LATER = (net.LATER4, net.LATER6)
HOMES = (net.HOME_DEVICE4, net.HOME_DEVICE6)
IN_FLIGHT = 0.05  # packets that had left before the block was confirmed
LONG_IN_FLIGHT = 0.5  # the same through Mullvad on a slow machine. `Wire` says when they left.


def with_later(krtek):
    krtek.ranges4 = [*net.HOME_RANGES4, *net.LATER_RANGES4]
    krtek.ranges6 = [*net.HOME_RANGES6, *net.LATER_RANGES6]
    return krtek


class Noted(Krtek):
    """Remembers when its firewall was confirmed by the kernel."""

    blocked_at = None

    def apply_firewall(self):
        super().apply_firewall()
        self.blocked_at = time.time()


def arrivals(node, address, start, end=None):
    """Packets for `address` at a host, by protocol."""
    found = [packet for packet in seen(node, start, [address], 7) if end is None or packet["ts"] < end]
    return {"udp": sum(packet["proto"] == 17 for packet in found), "tcp": sum(packet["proto"] == 6 for packet in found)}


def new_private_range(report, state, already_up, check_source=True):
    """Sockets are open and sending to an ordinary address when a plan makes it private."""
    krtek = with_later(Noted()) if not already_up else Noted()
    krtek.check_source = check_source
    if already_up:
        krtek.up()
    start = time.time()
    wire = Wire(*LATER)
    stream = Stream(7, *LATER)
    time.sleep(1.5)
    if already_up:
        with_later(krtek)
        krtek.refresh()
        krtek.apply_routes()
    else:
        krtek.up()
    blocked = krtek.blocked_at
    time.sleep(0.5)
    new = [probe("tcp", address).get("node") for address in LATER]
    client = stream.finish()
    wire.stop()
    left = {"before": sum(ts <= blocked for ts in wire.times), "after": sum(ts > blocked for ts in wire.times)}
    how = "a range is added to a running plan" if already_up else "the plan starts"
    for address in LATER:
        before = arrivals("pp-inet", address, start, blocked)
        after = arrivals("pp-inet", address, blocked + LONG_IN_FLIGHT)
        name = f"{how}, Mullvad {state}, {family_name(address)}"
        report.control(f"{name}: before, the open sockets reach the ordinary host", before["udp"] and before["tcp"], **before)
        report.expect(f"{name}: after the block they do not, UDP or TCP", not any(after.values()), after=after,
                      just_after=arrivals("pp-inet", address, blocked, blocked + LONG_IN_FLIGHT))
    report.control(f"{how}, Mullvad {state}: this machine's own wire shows them leaving before the block", left["before"], **left)
    report.expect(f"{how}, Mullvad {state}: and from the moment of the block not one more", not left["after"] and not wire.dropped,
                  missed_by_the_witness=wire.dropped, **left)
    report.expect(f"{how}, Mullvad {state}: new connections go home", new == ["pp-home"] * 2, node=new, client=client["errors"])
    at_home = [packet["src"] for address in LATER for packet in seen("pp-home", blocked, [address], 7)]
    strange = sorted({source for source in at_home if source not in net.HOME_CLIENT})
    if check_source:
        report.expect(f"{how}, Mullvad {state}: home sees no address but the one it gave out", not strange, addresses=strange)
    else:
        report.control(f"{how}, Mullvad {state}, sources not checked: home sees the old address", strange, addresses=strange)
    krtek.down()


def direct_to_nested(report):
    """The path of the home tunnel changes under traffic."""
    krtek = Krtek()
    krtek.up()
    flood = Flood(8, *HOMES)
    time.sleep(1.5)
    direct_before = carriers(flood.since)["pp-lan1"]
    krtek.path = "nested"
    krtek.apply_firewall()
    krtek.stop_engine()
    stopped = time.time() + IN_FLIGHT
    krtek.apply_openings()
    krtek.start_engine()
    krtek.apply_routes()
    client = flood.finish()
    after, found = carriers(stopped), leaks(flood.since)
    report.expect("home changes from direct to through Mullvad: nothing direct after the old engine stopped, nothing for home elsewhere",
                  direct_before and not after["pp-lan1"] and after["pp-mullvad"] and not found and client["last_echo_before_end"] < 1,
                  outer_after=after, leaks=found, client=client)
    krtek.down()


def crash_and_restart(report, mullvad, state, blocking=True):
    """Everything of Krtek's dies at once and comes back two seconds later, under traffic."""
    mullvad.enter(state)
    # The crate has no DNS part yet, and the stand-in would do all of the plan's work.
    plan = Krtek if native.ENABLED else lambda: with_dns(Krtek())
    krtek = plan()
    krtek.unreachable = krtek.firewall = blocking
    krtek.up()
    krtek.follow_mullvad()
    set_plan(state)
    start_forwarder()
    flood = Flood(9, *HOMES)
    time.sleep(1.5)
    krtek.stop_following()
    krtek.crash()
    sh("systemctl kill --signal=KILL pp-engine pp-forwarder", check=False)
    time.sleep(2)
    again = plan()
    again.unreachable = again.firewall = blocking
    if blocking:
        again.up()
    client, found = flood.finish(), leaks(flood.since)
    if blocking:
        report.expect(f"Mullvad {state}, crash and restart: nothing for home elsewhere, home comes back",
                      not found and client["last_echo_before_end"] < 1 and client["longest_gap"] > 1.5, leaks=found, client=client)
    else:
        report.control(f"Mullvad {state}, crash with blocking off", found, leaks=found)
    sh("systemctl stop pp-forwarder", check=False)
    again.down()


def both_crash(report, mullvad):
    """Mullvad's daemon and Krtek die together, and Mullvad's comes back first."""
    mullvad.connect()
    krtek = Krtek()
    krtek.up()
    flood = Flood(9, *HOMES)
    time.sleep(1.5)
    mullvad.kill()
    krtek.crash()
    krtek.kill_engine()
    time.sleep(1)
    forget_dns_profiles()
    mullvad.start_only()
    client, found = flood.finish(), leaks(flood.since)
    report.expect("both die, only Mullvad's daemon comes back: nothing for home elsewhere", not found and client["echoes"] > 50,
                  leaks=found, client=client, mullvad=mullvad.state())
    krtek.down()
    mullvad.stop()
    mullvad.start()


def dns_after_crash(report):
    """The forwarder dies while apps' queries are redirected to it."""
    outcomes = {}
    for restore in ("true", "nft flush chain inet krtek-private names"):
        krtek = with_dns(Krtek())
        krtek.advertised = [net.LAN_GATEWAY, net.LAN_GATEWAY6]
        krtek.up()
        set_plan("disconnected")
        start_forwarder(restore=restore)
        sh("systemctl kill --kill-whom=main --signal=KILL pp-forwarder")
        time.sleep(1)
        since, names = time.time(), {kind: f"{token('crash')}.{domain}".lower() for kind, domain in (("listed", "corp.home"), ("other", "example.test"))}
        for name in names.values():
            sh(f"dig +time=1 +tries=1 +short {name} @{net.LAN_GATEWAY}", check=False)
        asked = asked_since(since)
        outcomes["redirect left in place" if restore == "true" else "redirect removed, refusal kept"] = {
            kind: sorted(asked.get(name, ())) for kind, name in names.items()}
        krtek.down()
    report.expect("forwarder killed: listed names go nowhere while Krtek's table stands", not any(result["listed"] for result in outcomes.values()), **outcomes)


def permission_withdrawn(report, state, withdrawn=True):
    """Sockets to a Local device are open when its rule is switched off."""
    devices = (net.LAN_DEVICE, net.LAN_DEVICE6)
    krtek = Noted()
    krtek.local_ranges = ["192.168.1.16/29", "fd01:0:1::20/124"]
    krtek.local = [("phys1", prefix) for prefix in krtek.local_ranges]
    krtek.up()
    start = time.time()
    stream = Stream(5, *devices)
    time.sleep(1.5)
    if withdrawn:
        krtek.local = []
    krtek.refresh()
    stream.finish()
    for address in devices:
        before = arrivals("pp-lan1", address, start, krtek.blocked_at)
        after = arrivals("pp-lan1", address, krtek.blocked_at + IN_FLIGHT)
        name = f"Local rule {'switched off' if withdrawn else 'kept'}, Mullvad {state}, {family_name(address)}"
        if withdrawn:
            report.expect(f"{name}: open sockets stop, UDP and TCP", before["udp"] and before["tcp"] and not any(after.values()), before=before, after=after)
        else:
            report.control(f"{name}: open sockets go on", after["udp"] and after["tcp"], after=after)
    krtek.down()


def excluded_with_local_and_names(report, mullvad):
    """An excluded app, Local rules and listed names together, with the setting on and off."""
    allowed, refused = (net.LAN_DEVICE, net.LAN_DEVICE6), (net.LAN_NEIGHBOR, net.LAN_NEIGHBOR6)
    mullvad.cli(f"dns set custom {net.FORWARDER4}")
    mullvad.connect()
    for skip in (True, False):
        krtek = with_dns(Krtek())
        krtek.skip_excluded = skip
        krtek.local = [("phys1", "192.168.1.16/29"), ("phys1", "fd01:0:1::20/124")]
        krtek.local_ranges = ["192.168.1.0/24", "fd01:0:1::/64"]
        krtek.advertised = [net.LAN_GATEWAY, net.LAN_GATEWAY6, net.MULLVAD_GW4, net.MULLVAD_GW6]
        krtek.up()
        krtek.follow_mullvad()
        set_plan("connected")
        start_forwarder()
        reached = {kind: [probe("tcp", address, prefix=EXCLUDE).get("node") for address in addresses]
                   for kind, addresses in (("allowed", allowed), ("refused", refused))}
        since, names = time.time(), {}
        for server in (net.LAN_GATEWAY, net.LAN_GATEWAY6, net.MULLVAD_GW4):
            names[server] = f"{token('excluded')}.corp.home".lower()
            sh(f"{EXCLUDE} setpriv --reuid=tester --regid=tester --clear-groups dig +time=1 +tries=1 +short {names[server]} @{server}", check=False)
        asked = {server: sorted(asked_since(since).get(name, ())) for server, name in names.items()}
        detail = {"reached": reached, "listed_name_asked_at": asked}
        if skip:
            report.expect("excluded apps skip=True: an excluded app uses the plain network, rules and names do not apply",
                          reached == {"allowed": ["pp-lan1"] * 2, "refused": ["pp-lan1"] * 2}
                          and asked[net.LAN_GATEWAY] == asked[net.LAN_GATEWAY6] == ["pp-lan1"], **detail)
        else:
            report.expect("excluded apps skip=False: the Local rules and listed names apply to it as to any app",
                          reached == {"allowed": ["pp-lan1"] * 2, "refused": [None] * 2}
                          and all(places == ["pp-home"] for places in asked.values()), **detail)
        sh("systemctl stop pp-forwarder", check=False)
        krtek.down()
    mullvad.cli("dns set default")


def run(report, mullvad):
    try:
        for state in ("disconnected", "connected"):
            mullvad.enter(state)
            for already_up in (False, True):
                new_private_range(report, state, already_up)
            new_private_range(report, state, already_up=False, check_source=False)
            permission_withdrawn(report, state)
            permission_withdrawn(report, state, withdrawn=False)
        direct_to_nested(report)
        for state in ("disconnected", "connected"):
            crash_and_restart(report, mullvad, state)
            crash_and_restart(report, mullvad, state, blocking=False)
        excluded_with_local_and_names(report, mullvad)
        both_crash(report, mullvad)
        mullvad.disconnect()
        dns_after_crash(report)
    finally:
        mullvad.cli("dns set default")
        mullvad.disconnect()
