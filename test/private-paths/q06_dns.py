"""Q6: a DNS forwarder on loopback, with each way Linux manages DNS."""

import json
import pathlib
import time

import net
from check import queries, token
from client import DNS_DIRECT_MARK, DNS_TUNNEL_MARK, MULLVAD_IFACE, Krtek, wait_for
from net import RESOLV_CONF, sh

QUESTION, TITLE = 6, "DNS forwarder on loopback"
LISTEN = (net.FORWARDER4, net.FORWARDER6)
# Whether the DNS servers in use have an IPv4 or an IPv6 address.
SERVERS = {
    4: {"lan": net.LAN_GATEWAY, "home": net.HOME_DNS, "mullvad": net.MULLVAD_GW4, "listen": net.FORWARDER4},
    6: {"lan": net.LAN_GATEWAY6, "home": net.HOME_DNS6, "mullvad": net.MULLVAD_GW6, "listen": net.FORWARDER6},
}
DNS_LINK = "krtek-dns"  # systemd-resolved and NetworkManager attach DNS to a link
PLAN = net.STATE / "dns-plan.json"
RESTORE = net.STATE / "dns-restore.sh"
NM_CONF = pathlib.Path("/etc/NetworkManager/conf.d/90-private-paths.conf")


def write_resolv_conf(server):
    RESOLV_CONF.unlink(missing_ok=True)
    RESOLV_CONF.write_text(f"nameserver {server}\n")


# Per manager: how the system is set up, how it is pointed at the forwarder, how that is undone.


def resolved_setup(use):
    net.use_resolved()
    sh(f"resolvectl dns phys1 {use['lan']}")


def resolved_point(use):
    sh(f"ip link add {DNS_LINK} type dummy && ip link set {DNS_LINK} up && ip addr add 10.255.255.1/32 dev {DNS_LINK}")
    sh(f"resolvectl dns {DNS_LINK} {use['listen']}")
    sh(f"resolvectl domain {DNS_LINK} '~.'")


def nm_setup(use):
    net.stop_resolved()
    NM_CONF.write_text("[main]\ndns=default\nrc-manager=file\nno-auto-default=*\n")
    sh("systemctl restart NetworkManager")
    time.sleep(2)
    sh("nmcli connection delete pp-lan", check=False)
    sh("nmcli device set phys1 managed yes")
    dns = "ipv6.dns" if ":" in use["lan"] else "ipv4.dns"
    sh(
        f"nmcli connection add type ethernet con-name pp-lan ifname phys1 ipv4.method manual"
        f" ipv4.addresses {net.LAN_CLIENT['pp-lan1']}/24 ipv4.gateway {net.LAN_GATEWAY} {dns} {use['lan']}"
        f" ipv6.method manual ipv6.addresses 2001:db8:1::2/64,{net.LAN_CLIENT6['pp-lan1']}/64 ipv6.gateway 2001:db8:1::1"
    )
    sh("nmcli connection up pp-lan")
    wait_for(lambda: use["lan"] in RESOLV_CONF.read_text(), 10, "NetworkManager to write resolv.conf")


def nm_point(use):
    # A negative priority makes NetworkManager use only this connection's servers.
    name = "ipv6" if ":" in use["listen"] else "ipv4"
    sh(
        f"nmcli connection add type dummy con-name {DNS_LINK} ifname {DNS_LINK}"
        f" ipv4.method manual ipv4.addresses 10.255.255.1/32 ipv6.method manual ipv6.addresses fd6b:7274:656b::1/128"
        f" {name}.dns {use['listen']} {name}.dns-priority -100"
    )
    sh(f"nmcli connection up {DNS_LINK}")


def resolvconf_setup(use):
    net.stop_resolved()
    write_resolv_conf(use["lan"])
    sh("resolvconf -u")  # makes it accept /etc/resolv.conf as its own
    sh("resolvconf -a phys1", stdin=f"nameserver {use['lan']}\n")


def resolvconf_point(use):
    sh("resolvconf -a lo.krtek -m 0 -x", stdin=f"nameserver {use['listen']}\n")


def file_setup(use):
    net.stop_resolved()
    write_resolv_conf(use["lan"])


def file_point(use):
    sh(f"cp /etc/resolv.conf {net.STATE}/resolv.conf.saved")
    write_resolv_conf(use["listen"])


MANAGERS = {
    "systemd-resolved": (resolved_setup, resolved_point, f"ip link del {DNS_LINK}"),
    "NetworkManager": (nm_setup, nm_point, f"nmcli connection delete {DNS_LINK}"),
    "resolvconf": (resolvconf_setup, resolvconf_point, "resolvconf -d lo.krtek"),
    "resolv.conf": (file_setup, file_point, f"cp {net.STATE}/resolv.conf.saved /etc/resolv.conf"),
}


def set_plan(state, use=SERVERS[4]):
    """Where the forwarder sends other names in each of Mullvad's states."""
    other = {
        "disconnected": {"server": use["lan"], "mark": DNS_DIRECT_MARK},
        "connected": {"server": use["mullvad"], "mark": DNS_TUNNEL_MARK},
        "error": None,
    }[state]
    PLAN.write_text(json.dumps({
        "listen": LISTEN, "listed": ["corp.home"], "home": {"server": use["home"], "mark": DNS_TUNNEL_MARK}, "other": other,
    }))


OTHER_NODE = {"disconnected": "pp-lan1", "connected": "pp-mullvad", "error": None}


def with_dns(krtek):
    """What the plan has to say about DNS for the forwarder to work."""
    krtek.forwarder_upstream = [(MULLVAD_IFACE, net.MULLVAD_GW4), (MULLVAD_IFACE, net.MULLVAD_GW6)]
    krtek.resolvers = [net.LAN_GATEWAY, net.LAN_GATEWAY6]
    return krtek


def start_forwarder(point=lambda use: None, restore="true", use=SERVERS[4]):
    sh(f"ip -6 addr replace {net.FORWARDER6}/128 dev lo nodad")
    RESTORE.write_text(f"#!/bin/sh\n{restore}\n")
    RESTORE.chmod(0o755)
    # systemd runs ExecStopPost even after SIGKILL, so a dead forwarder never keeps system DNS.
    sh(f"systemd-run --quiet --collect --unit=pp-forwarder -p ExecStopPost={RESTORE} python3 {net.HERE}/forwarder.py {PLAN}")
    wait_for(lambda: f"{net.FORWARDER4}:53" in sh("ss -Hlnu"), 5, "the forwarder")
    point(use)


def lookup(name, family=4):
    """What any app does: ask the system resolver. Returns the answering server's number."""
    answer = sh(f"timeout 12 getent ahostsv{family} {name}", check=False).split()[:1]
    return [address.replace("::", ".").rsplit(".", 1)[1] for address in answer]


def lookup_tcp(name, family=4):
    """The same over TCP, through whatever server resolv.conf names."""
    kind = "AAAA" if family == 6 else "A"
    answer = sh(f"dig +tcp +time=3 +tries=1 +short {name} {kind}", check=False).split()[:1]
    return [address.replace("::", ".").rsplit(".", 1)[1] for address in answer if not address.startswith(";")]


def names():
    unique = token("dns").lower()
    return f"{unique}.corp.home", f"{unique}.example.test"


def ask_both(tcp=False, family=4):
    listed, other = names()
    since = time.time()
    ask = lookup_tcp if tcp else lookup
    answers = {"listed": ask(listed, family), "other": ask(other, family)}
    return {"answers": answers, "listed_asked": queries(listed, since), "other_asked": queries(other, since)}


def hosts(servers):
    return {server.split("/")[0] for server in servers}


def check_state(report, manager, state, family):
    expected = {OTHER_NODE[state]} - {None}
    for tcp in (False, True):
        seen = ask_both(tcp, family)
        report.expect(f"{manager}, IPv{family}, Mullvad {state}, {'TCP' if tcp else 'UDP'}: the system resolver's names only where they belong",
                      hosts(seen["listed_asked"]) == {"pp-home"} and seen["answers"]["listed"] == ["105"]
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


def check_manager(report, mullvad, manager, family):
    setup, point, restore = MANAGERS[manager]
    use = SERVERS[family]
    setup(use)
    failures = mullvad.failed_connects
    plain = ask_both(family=family)
    report.control(f"{manager}, IPv{family}: without the forwarder a listed name goes to the network's DNS",
                   hosts(plain["listed_asked"]) == {"pp-lan1"}, **plain)
    krtek = with_dns(Krtek())
    krtek.up()
    krtek.follow_mullvad()
    set_plan("disconnected", use)
    start_forwarder(point, restore, use)
    try:
        for state in ("disconnected", "connected", "error"):
            mullvad.enter(state)
            set_plan(state, use)
            wait_for(lambda: all(krtek.in_step()), 5, "Krtek to follow")
            time.sleep(1)
            check_state(report, manager, state, family)
        mullvad.disconnect()
        set_plan("disconnected", use)
        krtek.kill_engine()
        time.sleep(1)
        down = ask_both(family=family)
        report.expect(f"{manager}, IPv{family}, home down: listed names fail and are asked nowhere",
                      not down["answers"]["listed"] and not down["listed_asked"] and hosts(down["other_asked"]) == {"pp-lan1"}, **down)
        # A crash ends the main process only. Killing the whole unit also kills the restore step.
        sh("systemctl kill --kill-whom=main --signal=KILL pp-forwarder")
        time.sleep(2)
        after = ask_both(family=family)
        report.expect(f"{manager}, IPv{family}, forwarder killed: system DNS is back", hosts(after["other_asked"]) == {"pp-lan1"}, **after)
    finally:
        sh("systemctl stop pp-forwarder", check=False)
        krtek.down()
        mullvad.disconnect()
        report.note(f"{manager}: connects that ended in Mullvad's error state and were repeated",
                    count=mullvad.failed_connects - failures)


def beside_mullvads_own_dns(report, mullvad):
    """Mullvad left to configure system DNS itself while the forwarder is also configured."""
    setup, point, restore = MANAGERS["systemd-resolved"]
    setup(SERVERS[4])
    refused = sh(f"resolvectl dns lo {net.FORWARDER4} 2>&1", check=False)
    report.note("systemd-resolved given DNS for the loopback link", answer=refused or "accepted")
    mullvad.cli("dns set default")
    krtek = with_dns(Krtek())
    krtek.up()
    krtek.follow_mullvad()
    set_plan("connected")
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
    net.use_resolved()
    outcomes = {}
    for setting in ("default", f"custom {net.FORWARDER4}"):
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
    custom = outcomes[f"custom {net.FORWARDER4}"]
    krtek = with_dns(Krtek())
    mullvad.connect()
    krtek.up()
    since, (_, name) = time.time(), names()
    sh(f"python3 {net.HERE}/probe.py dns {net.MULLVAD_GW4} {name} {DNS_TUNNEL_MARK}", check=False)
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
        mullvad.cli(f"dns set custom {net.FORWARDER4}")
        for manager in MANAGERS:
            for family in SERVERS:
                check_manager(report, mullvad, manager, family)
        nm_setup(SERVERS[4])
        restart_after_kill(report, mullvad)
    finally:
        mullvad.cli("dns set default")
        restore_machine()
