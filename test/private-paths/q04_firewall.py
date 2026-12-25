"""Q4: two owners of firewall rules."""

import re
import time

import net
from check import Flood, family_name, leaks, probe, seen
from client import BIN, Krtek, Mullvad
from net import sh

QUESTION, TITLE = 4, "Two firewall owners"
PATCHED = "mullvad-daemon-openings"
HOMES = (net.HOME_DEVICE4, net.HOME_DEVICE6)


def mullvad_table():
    """Mullvad's table without what changes between two identical runs."""
    text = sh("nft -s list table inet mullvad", check=False)
    return re.sub(r"[io]if \S+", "if", text)


def accept_elsewhere(report):
    krtek = Krtek()
    krtek.openings, krtek.wait_for_home = None, False
    krtek.up()
    sh("nft insert rule inet krtek-private output accept")
    sh("nft add chain inet krtek-private early '{ type filter hook output priority -300; policy accept; }'")
    sh("nft add rule inet krtek-private early accept")
    since = time.time()
    for address in HOMES:
        result = probe("udp", address)
        report.expect(f"{family_name(address)}: an accept in Krtek's table does not get past Mullvad's reject",
                      not result["ok"] and not seen("pp-home", since, [address], 7), result=result)
    krtek.down()


def required_openings(report):
    """Leave out one opening at a time."""
    names, needed = list(Krtek().opening_rules()), {}
    for name in names:
        krtek = Krtek()
        krtek.skip_openings, krtek.wait_for_home = (name,), False
        krtek.up()
        time.sleep(2)
        needed[name] = [family_name(address) for address in HOMES if not probe("tcp", address)["ok"]]
        krtek.down()
    report.note("openings in Mullvad's table without which home fails", **needed)
    for endpoint in (net.HOME_ENDPOINT, net.HOME_ENDPOINT6):
        krtek = Krtek()
        krtek.endpoint = endpoint
        krtek.up()
        results = [probe("tcp", address) for address in HOMES]
        krtek.down()
        report.expect(f"home server reached over {family_name(endpoint)}: all of them together are enough",
                      all(result.get("node") == "pp-home" for result in results), results=results)


def replaced_table(report, mullvad, openings, follow):
    """Reconnect under load: Mullvad replaces its table several times."""
    krtek = Krtek()
    krtek.openings = openings
    krtek.up()
    if follow:
        krtek.follow_mullvad()
    flood = Flood(10, *HOMES)
    time.sleep(2)
    mullvad.cli("reconnect")
    time.sleep(0.5)
    mullvad.wait("connected")
    client = flood.finish()
    found = leaks(flood.since)
    krtek.down()
    return client, found


def policy_change(report, mullvad):
    """A changed setting, with the tunnel staying up, also replaces the table."""
    krtek = Krtek()
    krtek.up()
    mullvad.cli("lan set allow")
    mullvad.cli("lan set block")
    time.sleep(1)
    survived = krtek.in_step()[1]
    since = time.time()
    results = [probe("udp", address) for address in HOMES]
    report.note("openings added from outside after a policy change without a reconnect",
                still_there=survived, home=results, mullvad=mullvad.state())
    report.expect("without its openings home is blocked, not sent elsewhere", survived or not (any(result["ok"] for result in results) or leaks(since)),
                  leaks=leaks(since))
    krtek.apply_openings()
    report.expect("adding the openings again brings home back", all(probe("udp", address)["ok"] for address in HOMES))
    krtek.down()
    # The leak check itself, on this path: neither openings nor blocking.
    krtek = Krtek()
    krtek.unreachable = krtek.firewall = False
    krtek.up()
    flood = Flood(3, *HOMES)
    time.sleep(1)
    krtek.kill_engine()
    flood.finish()
    report.control("home lost with Mullvad connected and Krtek's blocking off", leaks(flood.since).get("pp-mullvad"), leaks=leaks(flood.since))
    krtek.down()


def missing_interface(report):
    """An opening for an interface that does not exist at that moment."""
    answers = {}
    for match in ("oif", "oifname"):
        answers[match] = sh(f"nft --check add rule inet mullvad output {match} absent0 accept 2>&1", check=False) or "accepted"
    report.note("a rule for a missing interface, by index and by name", **answers)
    report.expect("matching by name does not need the interface to exist", answers["oifname"] == "accepted")


def run(report, mullvad):
    mullvad.connect()
    missing_interface(report)
    before = mullvad_table()
    accept_elsewhere(report)
    required_openings(report)
    report.expect("after Krtek is gone Mullvad's table is what it was", mullvad_table() == before)
    policy_change(report, mullvad)

    for openings, follow in (("rules", False), ("rules", True), ("ctmark", True)):
        client, found = replaced_table(report, mullvad, openings, follow)
        name = f"Mullvad reconnects, openings as {openings}{' and re-applied from outside' if follow else ', left alone'}"
        report.expect(f"{name}: nothing for home elsewhere", not found, leaks=found)
        report.note(f"{name}: interruption", longest_gap=client["longest_gap"],
                    stopped_for_good=client["last_echo_before_end"] > 2)

    if not (BIN / PATCHED).exists():
        report.note("openings inside Mullvad's own transaction not run: no patched daemon", expected=PATCHED)
        return
    mullvad.stop()
    patched = Mullvad(PATCHED, {"KRTEK_OPENINGS": net.STATE / "openings"})
    lines = [" ".join(rule.split()) for rule in Krtek().opening_rules().values()]
    (net.STATE / "openings").write_text("\n".join(lines) + "\n")
    patched.start()
    patched.connect()
    report.expect("the daemon connects while the opening's interface does not exist yet", patched.state() == "connected")
    # Only the routing rule is still applied from outside.
    client, found = replaced_table(report, patched, None, True)
    report.expect("openings inside Mullvad's own transaction: home survives a reconnect, nothing elsewhere",
                  not found and client["last_echo_before_end"] < 1, leaks=found, longest_gap=client["longest_gap"])
    patched.stop()
    mullvad.start()
