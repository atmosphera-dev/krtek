"""Q9: Mullvad's app exclusion and lockdown mode beside the home table."""

import re
import time

import net
from check import Flood, family_name, leaks, probe
from client import BIN, Krtek
from net import sh
from q04_firewall import mullvad_table

QUESTION, TITLE = 9, "Excluded apps and lockdown"
EXCLUDE = f"{BIN}/mullvad-exclude"
# What the web server sees as the client, over IPv4 and IPv6.
DIRECT, IN_MULLVAD = ["203.0.113.2", "2001:db8:1::2"], ["198.51.100.10", "2001:db8:a::10"]
HOMES = (net.HOME_DEVICE4, net.HOME_DEVICE6)


def web_paths():
    return {
        "app": [probe("tcp", web).get("saw") for web in (net.WEB4, net.WEB6)],
        "excluded app": [probe("tcp", web, prefix=EXCLUDE).get("saw") for web in (net.WEB4, net.WEB6)],
    }


def exclusion(report, mullvad):
    mullvad.connect()
    upstream = web_paths()
    report.expect("upstream: an excluded app leaves Mullvad, others stay in",
                  upstream == {"app": IN_MULLVAD, "excluded app": DIRECT}, saw=upstream)
    for skip in (False, True):
        krtek = Krtek()
        krtek.skip_excluded = skip
        krtek.up()
        beside = web_paths()
        report.expect(f"with the home table, excluded apps skip={skip}: the same web paths", beside == upstream, saw=beside)
        for home in HOMES:
            since = time.time()
            app, excluded = probe("tcp", home), probe("tcp", home, prefix=EXCLUDE)
            found, name = leaks(since), f"{family_name(home)}, skip={skip}"
            report.expect(f"{name}: an ordinary app reaches home", app.get("node") == "pp-home", result=app)
            if skip:
                report.expect(f"{name}: an excluded app's home traffic goes to the plain network, as without Krtek",
                              not excluded["ok"] and set(found) <= {"pp-lan1", "pp-inet"} and found, leaks=found, result=excluded)
            else:
                report.note(f"{name}: an excluded app and a home address", result=excluded, leaks=found)
        krtek.down()


def excluded_packets(**settings):
    """An excluded app sends to home while the routing rule sends marked packets to the plain network.

    Krtek's own marked traffic needs that rule. Mullvad marks the app's packets and
    has them rerouted from the home tunnel to the physical link inside the output hook.
    """
    krtek = Krtek()
    krtek.rule_skips_mark = True
    for name, value in settings.items():
        setattr(krtek, name, value)
    krtek.up()
    flood = Flood(3, *HOMES, prefix=EXCLUDE)
    client = flood.finish()
    found = {name: leaks(flood.since, ranges) for name, ranges in (("IPv4", net.HOME_RANGES4), ("IPv6", net.HOME_RANGES6))}
    dropped = sum(int(count) for count in re.findall(r"counter packets (\d+) bytes \d+ drop", sh("nft list chain inet krtek-private leaving", check=False)))
    krtek.down()
    return {"leaks": found, "dropped_after_rerouting": dropped, "client": client}


def any_leak(result):
    return any(result["leaks"].values())


def stale_interface(report):
    """Does a block in the output hook see where a rerouted packet really goes?"""
    both = excluded_packets()
    report.expect("excluded app, blocked before and after rerouting: nothing for home elsewhere", not any_leak(both), **both)
    before = excluded_packets(block_after_reroute=False)
    report.note("excluded app, blocked only in the output hook", missed_by_output_hook=any_leak(before), **before)
    after = excluded_packets(block_before_reroute=False)
    report.expect("excluded app, blocked only in postrouting: nothing gets out and the rule's own counter shows why",
                  not any_leak(after) and after["dropped_after_rerouting"], **after)
    off = excluded_packets(firewall=False)
    report.control("excluded app with the block off, both families", all(found.get("pp-lan1") for found in off["leaks"].values()), **off)


def engine_killed(report):
    krtek = Krtek()
    krtek.up()
    flood = Flood(3, *HOMES, prefix=EXCLUDE)
    time.sleep(1)
    krtek.kill_engine()
    client = flood.finish()
    found = leaks(flood.since)
    report.expect("skip=False, engine killed: an excluded app's home traffic goes nowhere", not found, leaks=found, client=client)
    krtek.down()


def disconnected(report, mullvad):
    """With Mullvad off its marking is gone, so nothing tells Krtek which apps are excluded."""
    mullvad.disconnect()
    krtek = Krtek()
    krtek.skip_excluded = True
    krtek.up()
    report.note("Mullvad off, skip=True, relying on Mullvad's mark: excluded app reaches home",
                reached=[probe("tcp", home, prefix=EXCLUDE)["ok"] for home in HOMES])
    krtek.mark_excluded = True
    krtek.refresh()
    for home in HOMES:
        since = time.time()
        app, excluded = probe("tcp", home), probe("tcp", home, prefix=EXCLUDE)
        found = leaks(since)
        report.expect(f"{family_name(home)}, Mullvad off, skip=True, Krtek copies Mullvad's marking: excluded apps skip home, others use it",
                      app.get("node") == "pp-home" and not excluded["ok"] and found.get("pp-lan1"),
                      app=app, excluded=excluded, leaks=found)
    krtek.down()


def reachable(*addresses):
    return [probe("tcp", address)["ok"] for address in addresses]


def lockdown(report, mullvad):
    mullvad.cli("lockdown-mode set on")
    time.sleep(1)
    upstream, webs = mullvad_table(), (net.WEB4, net.WEB6)
    report.expect("upstream: lockdown blocks the web while disconnected", not any(reachable(*webs)))
    krtek = Krtek()
    krtek.openings, krtek.wait_for_home = None, False
    krtek.up()
    report.expect("lockdown with the home table and no openings: everything stays blocked", not any(reachable(*HOMES, *webs)))
    report.expect("and Mullvad's table is untouched", mullvad_table() == upstream)
    krtek.down()
    krtek = Krtek()
    krtek.up()
    report.expect("lockdown with openings: home works, the web stays blocked", all(reachable(*HOMES)) and not any(reachable(*webs)))
    krtek.down()
    report.expect("after Krtek is gone the lockdown table is what it was", mullvad_table() == upstream)
    mullvad.cli("lockdown-mode set off")


def run(report, mullvad):
    try:
        exclusion(report, mullvad)
        stale_interface(report)
        engine_killed(report)
        disconnected(report, mullvad)
        lockdown(report, mullvad)
    finally:
        mullvad.cli("lockdown-mode set off")
        mullvad.disconnect()
