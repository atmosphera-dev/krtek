"""Q2: home ranges stay blocked when home is down."""

import time

import net
from check import Flood, leaks
from client import HOME_IFACE, Krtek
from net import ns, sh

QUESTION, TITLE = 2, "Home ranges stay blocked when home is down"
TARGETS = (net.HOME_DEVICE4, net.HOME_DEVICE6)


def fail(krtek, how):
    if how == "peer dies":
        ns("pp-home", "ip link set homewg down")
    elif how == "interface deleted":
        sh(f"ip link del {HOME_IFACE}")
    elif how == "process killed":
        krtek.kill_engine()


def through_failure(krtek, how):
    """Traffic before, during and after the failure. Returns the client's view and the leaks."""
    krtek.up()
    flood = Flood(5, *TARGETS)
    time.sleep(1.5)
    fail(krtek, how)
    result = flood.finish()
    found = leaks(flood.since)
    krtek.down()
    if how == "peer dies":
        ns("pp-home", "ip link set homewg up")
    return result, found


def run(report, mullvad):
    for state in ("disconnected", "connected", "error"):
        mullvad.enter(state)
        for how in ("peer dies", "interface deleted", "process killed"):
            result, found = through_failure(Krtek(), how)
            report.expect(f"Mullvad {state}, {how}: nothing for home elsewhere",
                          not found and result["echoes"] > 50 and result["last_echo_before_end"] > 2,
                          leaks=found, client=result)
        if state == "error":
            continue  # Mullvad blocks everything itself here, so there is no leak to catch.
        for layer in ("unreachable", "firewall"):
            krtek = Krtek()
            setattr(krtek, layer, False)
            result, found = through_failure(krtek, "process killed")
            report.note(f"Mullvad {state}, process killed, {layer} off, the other layer alone", leaks=found)
        krtek = Krtek()
        krtek.unreachable = krtek.firewall = False
        result, found = through_failure(krtek, "process killed")
        where = "pp-lan1" if state == "disconnected" else "pp-mullvad"
        report.control(f"Mullvad {state}, process killed, blocking off", found.get(where), leaks=found, client=result)
    mullvad.disconnect()
