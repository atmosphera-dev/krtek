"""Q9: Mullvad's app exclusion and lockdown mode beside the home table."""

import time

import net
from check import Flood, leaks, probe, seen
from client import BIN, Krtek
from net import sh
from q04_firewall import mullvad_table

QUESTION, TITLE = 9, "Excluded apps and lockdown"
EXCLUDE = f"{BIN}/mullvad-exclude"
DIRECT, IN_MULLVAD = "203.0.113.2", "198.51.100.10"  # what the web server sees as the client


def web_paths():
    return {
        "app": probe("tcp", net.WEB4).get("saw"),
        "excluded app": probe("tcp", net.WEB4, prefix=EXCLUDE).get("saw"),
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
        since = time.time()
        app = probe("tcp", net.HOME_DEVICE4)
        excluded = probe("tcp", net.HOME_DEVICE4, prefix=EXCLUDE)
        found = leaks(since)
        report.expect(f"skip={skip}: an ordinary app reaches home", app.get("node") == "pp-home", result=app)
        if skip:
            report.expect("skip=True: an excluded app's home traffic goes to the plain network, as without Krtek",
                          not excluded["ok"] and set(found) <= {"pp-lan1", "pp-inet"} and found, leaks=found, result=excluded)
        else:
            report.note("skip=False: an excluded app and a home address", result=excluded, leaks=found)
        krtek.down()


def excluded_packets(**settings):
    """An excluded app sends to home while the routing rule sends marked packets to the plain network.

    Krtek's own marked traffic needs that rule. Mullvad marks the app's packets and
    has them rerouted from home0 to the physical link inside the output hook.
    """
    krtek = Krtek()
    krtek.rule_skips_mark = True
    for name, value in settings.items():
        setattr(krtek, name, value)
    krtek.up()
    flood = Flood(3, net.HOME_DEVICE4, prefix=EXCLUDE)
    client = flood.finish()
    found = leaks(flood.since)
    krtek.down()
    return {"leaks": found, "client": client}


def stale_interface(report):
    """Does a block in the output hook see where a rerouted packet really goes?"""
    both = excluded_packets()
    report.expect("excluded app, blocked before and after rerouting: nothing for home elsewhere", not both["leaks"], **both)
    before = excluded_packets(block_after_reroute=False)
    report.note("excluded app, blocked only in the output hook", missed_by_output_hook=bool(before["leaks"]), **before)
    after = excluded_packets(block_before_reroute=False)
    report.note("excluded app, blocked only in postrouting", missed_by_postrouting=bool(after["leaks"]), **after)
    off = excluded_packets(firewall=False)
    report.control("excluded app with the block off", off["leaks"].get("pp-lan1"), **off)


def engine_killed(report):
    krtek = Krtek()
    krtek.up()
    flood = Flood(3, net.HOME_DEVICE4, prefix=EXCLUDE)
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
    excluded = probe("tcp", net.HOME_DEVICE4, prefix=EXCLUDE)
    report.note("Mullvad off, skip=True, relying on Mullvad's mark: excluded app reaches home", reached=excluded["ok"])
    krtek.mark_excluded = True
    krtek.refresh()
    since = time.time()
    app, excluded = probe("tcp", net.HOME_DEVICE4), probe("tcp", net.HOME_DEVICE4, prefix=EXCLUDE)
    report.expect("Mullvad off, skip=True, Krtek marks excluded apps itself: they skip home, others use it",
                  app.get("node") == "pp-home" and not excluded["ok"] and leaks(since).get("pp-lan1"),
                  app=app, excluded=excluded, leaks=leaks(since))
    krtek.down()


def lockdown(report, mullvad):
    mullvad.cli("lockdown-mode set on")
    time.sleep(1)
    upstream = mullvad_table()
    web = probe("tcp", net.WEB4)
    report.expect("upstream: lockdown blocks the web while disconnected", not web["ok"], result=web)
    krtek = Krtek()
    krtek.openings, krtek.wait_for_home = None, False
    krtek.up()
    home, web = probe("tcp", net.HOME_DEVICE4), probe("tcp", net.WEB4)
    report.expect("lockdown with the home table and no openings: everything stays blocked", not home["ok"] and not web["ok"],
                  home=home, web=web)
    report.expect("and Mullvad's table is untouched", mullvad_table() == upstream)
    krtek.down()
    krtek = Krtek()
    krtek.up()
    home, web = probe("tcp", net.HOME_DEVICE4), probe("tcp", net.WEB4)
    report.expect("lockdown with openings: home works, the web stays blocked", home["ok"] and not web["ok"], home=home, web=web)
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
