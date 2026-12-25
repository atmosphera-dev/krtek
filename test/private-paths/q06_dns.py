"""Q6: a DNS forwarder on loopback, with each way Linux manages DNS."""

import json
import pathlib
import time

import net
from check import queries, token
from client import MULLVAD_IFACE, MULLVAD_MARK, Krtek, wait_for
from net import RESOLV_CONF, sh

QUESTION, TITLE = 6, "DNS forwarder on loopback"
LISTEN = "127.0.10.53"
DNS_LINK = "krtek-dns"  # systemd-resolved and NetworkManager attach DNS to a link
PLAN = net.STATE / "dns-plan.json"
RESTORE = net.STATE / "dns-restore.sh"
NM_CONF = pathlib.Path("/etc/NetworkManager/conf.d/90-private-paths.conf")


def write_resolv_conf(server):
    RESOLV_CONF.unlink(missing_ok=True)
    RESOLV_CONF.write_text(f"nameserver {server}\n")


# Per manager: how the system is set up, how it is pointed at the forwarder, how that is undone.


def resolved_point():
    sh(f"ip link add {DNS_LINK} type dummy && ip link set {DNS_LINK} up && ip addr add 10.255.255.1/32 dev {DNS_LINK}")
    sh(f"resolvectl dns {DNS_LINK} {LISTEN}")
    sh(f"resolvectl domain {DNS_LINK} '~.'")


def nm_setup():
    net.stop_resolved()
    NM_CONF.write_text("[main]\ndns=default\nrc-manager=file\nno-auto-default=*\n")
    sh("systemctl restart NetworkManager")
    time.sleep(2)
    sh("nmcli connection delete pp-lan", check=False)
    sh("nmcli device set phys1 managed yes")
    sh(
        f"nmcli connection add type ethernet con-name pp-lan ifname phys1 ipv4.method manual"
        f" ipv4.addresses {net.LAN_CLIENT['pp-lan1']}/24 ipv4.gateway {net.LAN_GATEWAY} ipv4.dns {net.LAN_GATEWAY}"
        f" ipv6.method manual ipv6.addresses 2001:db8:1::2/64 ipv6.gateway 2001:db8:1::1"
    )
    sh("nmcli connection up pp-lan")
    wait_for(lambda: net.LAN_GATEWAY in RESOLV_CONF.read_text(), 10, "NetworkManager to write resolv.conf")


def nm_point():
    # A negative priority makes NetworkManager use only this connection's servers.
    sh(
        f"nmcli connection add type dummy con-name {DNS_LINK} ifname {DNS_LINK} ipv4.method manual"
        f" ipv4.addresses 10.255.255.1/32 ipv4.dns {LISTEN} ipv4.dns-priority -100 ipv6.method disabled"
    )
    sh(f"nmcli connection up {DNS_LINK}")


def resolvconf_setup():
    net.stop_resolved()
    write_resolv_conf(net.LAN_GATEWAY)
    sh("resolvconf -u")  # makes it accept /etc/resolv.conf as its own
    sh("resolvconf -a phys1", stdin=f"nameserver {net.LAN_GATEWAY}\n")


def file_setup():
    net.stop_resolved()
    write_resolv_conf(net.LAN_GATEWAY)


MANAGERS = {
    "systemd-resolved": (net.use_resolved, resolved_point, f"ip link del {DNS_LINK}"),
    "NetworkManager": (nm_setup, nm_point, f"nmcli connection delete {DNS_LINK}"),
    "resolvconf": (resolvconf_setup, lambda: sh("resolvconf -a lo.krtek -m 0 -x", stdin=f"nameserver {LISTEN}\n"), "resolvconf -d lo.krtek"),
    "resolv.conf": (
        file_setup,
        lambda: (sh(f"cp /etc/resolv.conf {net.STATE}/resolv.conf.saved"), write_resolv_conf(LISTEN)),
        f"cp {net.STATE}/resolv.conf.saved /etc/resolv.conf",
    ),
}


def set_plan(other):
    PLAN.write_text(json.dumps({
        "listen": LISTEN, "listed": ["corp.home"], "home": {"server": net.HOME_DNS, "mark": 0}, "other": other,
    }))


OTHER = {
    "disconnected": {"server": net.LAN_GATEWAY, "mark": MULLVAD_MARK},
    "connected": {"server": net.MULLVAD_GW4, "mark": 0},
    "error": None,
}
OTHER_NODE = {"disconnected": "pp-lan1", "connected": "pp-mullvad", "error": None}


def start_forwarder(point, restore):
    RESTORE.write_text(f"#!/bin/sh\n{restore}\n")
    RESTORE.chmod(0o755)
    # systemd runs ExecStopPost even after SIGKILL, so a dead forwarder never keeps system DNS.
    sh(f"systemd-run --quiet --collect --unit=pp-forwarder -p ExecStopPost={RESTORE} python3 {net.HERE}/forwarder.py {PLAN}")
    wait_for(lambda: f"{LISTEN}:53" in sh("ss -Hlnu"), 5, "the forwarder")
    point()


def lookup(name):
    """What any app does: ask the system resolver."""
    return sh(f"timeout 12 getent ahostsv4 {name}", check=False).split()[:1]


def names():
    unique = token("dns").lower()
    return f"{unique}.corp.home", f"{unique}.example.test"


def ask_both(tcp=False):
    listed, other = names()
    since = time.time()
    ask = (lambda name: sh(f"dig +tcp +time=3 +tries=1 +short {name} @{LISTEN}", check=False).split()) if tcp else lookup
    answers = {"listed": ask(listed), "other": ask(other)}
    return {"answers": answers, "listed_asked": queries(listed, since), "other_asked": queries(other, since)}


def hosts(servers):
    return {server.split("/")[0] for server in servers}


def check_state(report, manager, state):
    expected = {OTHER_NODE[state]} - {None}
    for tcp in (False, True):
        seen = ask_both(tcp)
        report.expect(f"{manager}, Mullvad {state}{', TCP to the forwarder' if tcp else ''}: each name only where it belongs",
                      hosts(seen["listed_asked"]) == {"pp-home"} and seen["answers"]["listed"] == ["192.0.2.105"]
                      and hosts(seen["other_asked"]) == expected, **seen)


def restart_after_kill(report, mullvad):
    """Upstream only: what a killed daemon leaves for the next one under NetworkManager."""
    mullvad.connect()
    outcomes = {}
    mullvad.kill()
    time.sleep(1)
    for clean in (False, True):
        mullvad.start(clean)
        mullvad.cli("connect")
        time.sleep(6)
        outcomes["old DNS profile removed" if clean else "as it is"] = mullvad.state()
        mullvad.stop()
    mullvad.start()
    report.note("upstream, NetworkManager: daemon killed while connected, then started again", **outcomes)


def check_manager(report, mullvad, manager):
    setup, point, restore = MANAGERS[manager]
    setup()
    failures = mullvad.failed_connects
    plain = ask_both()
    report.control(f"{manager}: without the forwarder a listed name goes to the network's DNS",
                   hosts(plain["listed_asked"]) == {"pp-lan1"}, **plain)
    krtek = Krtek()
    krtek.forwarder_upstream = [(MULLVAD_IFACE, net.MULLVAD_GW4)]
    krtek.up()
    krtek.follow_mullvad()
    set_plan(OTHER["disconnected"])
    start_forwarder(point, restore)
    try:
        for state in ("disconnected", "connected", "error"):
            mullvad.enter(state)
            set_plan(OTHER[state])
            wait_for(lambda: all(krtek.in_step()), 5, "Krtek to follow")
            time.sleep(1)
            check_state(report, manager, state)
        mullvad.disconnect()
        set_plan(OTHER["disconnected"])
        krtek.kill_engine()
        time.sleep(1)
        down = ask_both()
        report.expect(f"{manager}, home down: listed names fail and are asked nowhere",
                      not down["answers"]["listed"] and not down["listed_asked"] and hosts(down["other_asked"]) == {"pp-lan1"}, **down)
        # A crash ends the main process only. Killing the whole unit also kills the restore step.
        sh("systemctl kill --kill-whom=main --signal=KILL pp-forwarder")
        time.sleep(2)
        after = ask_both()
        report.expect(f"{manager}, forwarder killed: system DNS is back", hosts(after["other_asked"]) == {"pp-lan1"}, **after)
    finally:
        sh("systemctl stop pp-forwarder", check=False)
        krtek.down()
        mullvad.disconnect()
        report.note(f"{manager}: connects that ended in Mullvad's error state and were repeated",
                    count=mullvad.failed_connects - failures)


def beside_mullvads_own_dns(report, mullvad):
    """Mullvad left to configure system DNS itself while the forwarder is also configured."""
    setup, point, restore = MANAGERS["systemd-resolved"]
    setup()
    refused = sh(f"resolvectl dns lo {LISTEN} 2>&1", check=False)
    report.note("systemd-resolved given DNS for the loopback link", answer=refused or "accepted")
    mullvad.cli("dns set default")
    krtek = Krtek()
    krtek.forwarder_upstream = [(MULLVAD_IFACE, net.MULLVAD_GW4)]
    krtek.up()
    krtek.follow_mullvad()
    set_plan(OTHER["connected"])
    start_forwarder(point, restore)
    mullvad.connect()
    time.sleep(1)
    both = [ask_both() for _ in range(5)]
    report.control("Mullvad also sets system DNS: listed names reach Mullvad's DNS",
                   any("pp-mullvad" in hosts(seen["listed_asked"]) for seen in both),
                   listed_asked=[seen["listed_asked"] for seen in both])
    sh("systemctl stop pp-forwarder")
    krtek.down()
    mullvad.disconnect()


def one_setting_for_both(report, mullvad):
    """Mullvad's DNS setting decides system DNS and what its firewall lets through, together."""
    MANAGERS["systemd-resolved"][0]()
    outcomes = {}
    for setting in ("default", f"custom {LISTEN}"):
        mullvad.cli(f"dns set {setting}")
        mullvad.connect()
        time.sleep(1)
        since, (_, name) = time.time(), names()
        # The forwarder's own upstream query, before any system resolver is involved.
        sh(f"dig +time=1 +tries=1 +short {name} @{net.MULLVAD_GW4}", check=False)
        outcomes[setting] = {
            "system DNS changed": net.MULLVAD_GW4 in sh(f"resolvectl dns {MULLVAD_IFACE}", check=False),
            "firewall lets the forwarder ask Mullvad's DNS": bool(queries(name, since)),
        }
        mullvad.disconnect()
    report.note("what each DNS setting does", **outcomes)
    custom = outcomes[f"custom {LISTEN}"]
    krtek = Krtek()
    krtek.forwarder_upstream = [(MULLVAD_IFACE, net.MULLVAD_GW4)]
    mullvad.connect()
    krtek.up()
    since, (_, name) = time.time(), names()
    sh(f"dig +time=1 +tries=1 +short {name} @{net.MULLVAD_GW4}", check=False)
    report.expect("system DNS left alone and Mullvad's DNS opened separately: the forwarder can ask it",
                  not custom["system DNS changed"] and hosts(queries(name, since)) == {"pp-mullvad"})
    krtek.down()
    mullvad.disconnect()


def restore_machine():
    sh(f"nmcli connection delete {DNS_LINK}", check=False)
    sh(f"ip link del {DNS_LINK}", check=False)
    sh("nmcli connection delete pp-lan", check=False)
    sh("nmcli device set phys1 managed no", check=False)
    sh("resolvconf -d phys1", check=False)
    NM_CONF.unlink(missing_ok=True)
    sh("systemctl restart NetworkManager", check=False)
    net.use_resolved()
    net.phys(1)


def run(report, mullvad):
    mullvad.disconnect()
    try:
        one_setting_for_both(report, mullvad)
        beside_mullvads_own_dns(report, mullvad)
        # A loopback custom server makes Mullvad leave system DNS alone.
        mullvad.cli(f"dns set custom {LISTEN}")
        for manager in MANAGERS:
            check_manager(report, mullvad, manager)
        nm_setup()
        restart_after_kill(report, mullvad)
    finally:
        mullvad.cli("dns set default")
        restore_machine()
