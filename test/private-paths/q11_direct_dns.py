"""Q11: apps that ask a DNS server directly instead of the system resolver."""

import subprocess
import time

import net
from check import asked_since, queries, token
from client import Krtek, wait_for
from net import sh
from q06_dns import hosts, set_plan, start_forwarder, with_dns

QUESTION, TITLE = 11, "Apps that ask DNS servers directly"
SERVERS = {
    "Mullvad's DNS": (net.MULLVAD_GW4, net.MULLVAD_GW6),
    "the network's DNS": (net.LAN_GATEWAY, net.LAN_GATEWAY6),
    "a public DNS": (net.PUBLIC_DNS, net.PUBLIC_DNS6),
}
STATES = ("disconnected", "connected", "error")
# What hands out which server: on Android these are the only ones that are caught.
ADVERTISED = {"disconnected": "the network's DNS", "connected": "Mullvad's DNS", "error": None}
HOME, OUTSIDE = "pp-home", {"pp-lan1", "pp-lan2", "pp-inet", net.MANAGEMENT}


def ask_all():
    """An ordinary user's app asks every server for a listed and another name, all at once."""
    asked, processes, since = [], [], time.time()
    for server, addresses in SERVERS.items():
        for address in addresses:
            for tcp in (False, True):
                for kind, domain in (("listed", "corp.home"), ("other", "example.test")):
                    name = f"{token('direct')}.{domain}".lower()
                    command = f"setpriv --reuid=tester --regid=tester --clear-groups dig {'+tcp' if tcp else '+notcp'} +time=2 +tries=1 +short {name} @{address}"
                    processes.append(subprocess.Popen(command, shell=True, text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL))
                    asked.append({"server": server, "over": f"IPv{6 if ':' in address else 4} {'TCP' if tcp else 'UDP'}", "kind": kind, "name": name})
    for entry, process in zip(asked, processes):
        answer = process.communicate()[0].split()[:1]
        entry["answer"] = answer[0].rsplit(".", 1)[1] if answer and answer[0][0].isdigit() else None
    everywhere = asked_since(since)
    for entry in asked:
        entry["arrived"] = sorted(everywhere.get(entry["name"], ()))
    return asked


def summary(asked, kind):
    """Per server, where that kind of name arrived and who answered, over all four transports."""
    result = {}
    for entry in asked:
        if entry["kind"] == kind:
            place = f"{'+'.join(entry['arrived']) or 'nowhere'}, answer {entry['answer']}"
            result.setdefault(entry["server"], {}).setdefault(place, []).append(entry["over"])
    return result


def places(asked, kind, server=None):
    """Hosts that saw that kind of name."""
    chosen = [entry for entry in asked if entry["kind"] == kind and server in (None, entry["server"])]
    return set().union(*(entry["arrived"] for entry in chosen))


def answered(asked, kind, server, number):
    return all(entry["answer"] == number for entry in asked if entry["kind"] == kind and entry["server"] == server)


GUARDS = {
    "openings for everybody": {"marked_dns_only": False},
    "openings for the forwarder only": {},
    "advertised servers redirected": {"redirect": True},
    "and all other DNS servers refused": {"redirect": True, "other_dns": "reject"},
}


def with_guard(guard, state):
    krtek = with_dns(Krtek())
    for name, value in GUARDS[guard].items():
        if name == "redirect":
            krtek.advertised = [address for server in ("the network's DNS", "Mullvad's DNS") for address in SERVERS[server]]
        else:
            setattr(krtek, name, value)
    krtek.up()
    krtek.follow_mullvad()
    set_plan(state)
    start_forwarder()
    return krtek


def check_guard(report, mullvad, guard, state, upstream):
    krtek = with_guard(guard, state)
    wait_for(lambda: all(krtek.in_step()), 5, "Krtek to follow")
    asked = ask_all()
    listed, advertised = places(asked, "listed") - {HOME}, ADVERTISED[state]
    name, detail = f"Mullvad {state}, {guard}", {"listed": summary(asked, "listed"), "other": summary(asked, "other")}
    if guard == "openings for everybody":
        if state != "error":
            report.control(name, listed, **detail)
        else:
            report.note(name, **detail)
    elif guard == "openings for the forwarder only":
        report.note(name, listed_names_seen_by=sorted(listed), **detail)
    else:
        if advertised:
            report.expect(f"{name}: a listed name sent to {advertised} is answered by home",
                          places(asked, "listed", advertised) == {HOME} and answered(asked, "listed", advertised, "105"), **detail)
            number = {"connected": "104", "disconnected": "102"}[state]
            report.expect(f"{name}: other names sent to {advertised} still get its answer", answered(asked, "other", advertised, number))
        if state == "disconnected" and GUARDS[guard].get("other_dns") != "reject":
            report.note(f"{name}: a listed name sent to a public DNS, which Android does not catch either",
                        seen_by=sorted(places(asked, "listed", "a public DNS")))
        else:
            report.expect(f"{name}: no listed name arrives anywhere but at home", not listed, seen_by=sorted(listed), **({} if advertised else detail))
    if state != "disconnected":
        report.expect(f"{name}: Mullvad's own DNS protection holds, no query leaves its tunnel",
                      not (places(asked, "listed") | places(asked, "other")) & OUTSIDE
                      and places(asked, "other", "a public DNS") <= upstream, detail=summary(asked, "other"))
    sh("systemctl stop pp-forwarder", check=False)
    krtek.down()


OPEN_CONNECTION = """
import socket, struct, sys, time
server, first, second, go = sys.argv[1:]
def ask(sock, name):
    question = b'\\0\\1\\1\\0\\0\\1\\0\\0\\0\\0\\0\\0' + b''.join(bytes([len(l)]) + l.encode() for l in name.split('.')) + b'\\0\\0\\1\\0\\1'
    sock.sendall(struct.pack('!H', len(question)) + question)
    return len(sock.recv(600))
sock = socket.create_connection((server, 53), timeout=3)
ask(sock, first)
print('open', flush=True)
sys.stdin.readline()
try:
    print('answered' if ask(sock, second) else 'closed', flush=True)
except OSError as error:
    print(error, flush=True)
"""


def connection_already_open(report, guard):
    """A TCP connection to the network's DNS, opened before the redirect existed."""
    before, after = (f"{token('open')}.corp.home".lower() for _ in range(2))
    since = time.time()
    app = subprocess.Popen(["python3", "-c", OPEN_CONNECTION, net.LAN_GATEWAY, before, after, "go"], text=True,
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    app.stdout.readline()
    krtek = with_guard(guard, "disconnected")
    result = app.communicate("go\n")[0].strip()
    found = {"before": queries(before, since), "after": queries(after, since)}
    if GUARDS[guard].get("redirect"):
        report.expect(f"a DNS connection open before, {guard}: no listed name goes through it any more",
                      hosts(found["before"]) == {"pp-lan1"} and not found["after"], app=result, **found)
    else:
        report.control(f"a DNS connection open before, {guard}", hosts(found["after"]) == {"pp-lan1"}, app=result, **found)
    sh("systemctl stop pp-forwarder", check=False)
    krtek.down()


def run(report, mullvad):
    # Mullvad leaves system DNS alone with this, and its own DNS closed.
    try:
        for state in STATES:
            mullvad.cli("dns set default")
            mullvad.enter(state)
            time.sleep(1)
            plain = ask_all()
            report.note(f"Mullvad {state}, without Krtek", listed=summary(plain, "listed"), other=summary(plain, "other"))
            upstream = places(plain, "other", "a public DNS")
            mullvad.cli(f"dns set custom {net.FORWARDER4}")
            time.sleep(1)
            mullvad.wait(state)
            for guard in GUARDS:
                check_guard(report, mullvad, guard, state, upstream)
        mullvad.disconnect()
        for guard in ("openings for the forwarder only", "advertised servers redirected"):
            connection_already_open(report, guard)
    finally:
        mullvad.cli("dns set default")
        mullvad.disconnect()
