"""Q3: the home tunnel direct and through Mullvad."""

import time

import net
from check import Flood, events, leaks, probe, seen
from client import HOME_IFACE, MULLVAD_IFACE, Krtek, Mullvad
from net import sh

QUESTION, TITLE = 3, "Direct and through Mullvad"
CARRIER = [f"{net.HOME_ENDPOINT}/32"]


def carriers(since):
    """Where the home tunnel's outer packets were seen: on the LAN, or inside Mullvad."""
    return {node: len(seen(node, since, CARRIER, net.WG_PORT)) for node in ("pp-lan1", "pp-mullvad")}


def largest_datagram():
    """Largest UDP payload that comes back over home without fragmentation."""
    low, high = 500, 1600
    while high - low > 1:
        middle = (low + high) // 2
        low, high = (middle, high) if probe("udp", net.HOME_DEVICE4, middle)["ok"] else (low, middle)
    return low


def fragments_since(since):
    return sum(event["frag"] for node in ("pp-lan1", "pp-mullvad") for event in events(node, since, "packet"))


def check_path(report, path):
    krtek = Krtek()
    krtek.path = path
    since = time.time()
    krtek.up()
    result = probe("tcp", net.HOME_DEVICE4)
    found = carriers(since)
    right, wrong = ("pp-lan1", "pp-mullvad") if path == "direct" else ("pp-mullvad", "pp-lan1")
    report.expect(f"{path}: the outer packets take only that path",
                  result["ok"] and found[right] and not found[wrong], outer=found, result=result)

    mtu = int(sh(f"cat /sys/class/net/{HOME_IFACE}/mtu"))
    outer = int(sh(f"cat /sys/class/net/{MULLVAD_IFACE}/mtu"))
    since = time.time()
    largest = largest_datagram() + 28
    bulk4 = probe("tcp", net.HOME_DEVICE4, 2_000_000)
    bulk6 = probe("tcp", net.HOME_DEVICE6, 2_000_000)
    fragments = fragments_since(since)
    report.expect(f"{path}: MTU {mtu} carries full packets and bulk TCP unfragmented",
                  largest == mtu and bulk4["ok"] and bulk6["ok"] and not fragments,
                  home_mtu=mtu, mullvad_mtu=outer, largest_packet=largest, fragments=fragments, bulk=[bulk4, bulk6])
    krtek.down()

    # An MTU set after the start: GotaTun pads to the old one until it looks again.
    if path == "nested":
        krtek = Krtek()
        krtek.path, krtek.mtu = path, 1500
        krtek.up()
        time.sleep(1)
        since = time.time()
        if krtek.used_crate:
            krtek.mtu = None
            krtek.refresh()  # It would put back an MTU that someone else changed.
        else:
            sh(f"ip link set {HOME_IFACE} mtu {mtu}")
        early = probe("tcp", net.HOME_DEVICE4, 200_000)
        counts = [fragments_since(since)]
        time.sleep(4)
        since = time.time()
        late = probe("tcp", net.HOME_DEVICE4, 200_000)
        counts.append(fragments_since(since))
        report.note("nested: MTU lowered while running", fragments_at_once=counts[0], fragments_after_4_s=counts[1],
                    ok=[early["ok"], late["ok"]])
        krtek.down()

    # Too large on purpose: does the path notice, fragment or lose packets?
    krtek.mtu = mtu + 40
    since = time.time()
    krtek.up()
    largest = largest_datagram() + 28
    bulk = probe("tcp", net.HOME_DEVICE4, 200_000)
    fragments = fragments_since(since)
    report.note(f"{path}: MTU {krtek.mtu}, 40 too large", largest_packet=largest, bulk_ok=bulk["ok"], fragments=fragments)
    krtek.down()


def drop(mullvad, how):
    if how == "blocked":
        mullvad.block()
    elif how == "disconnected":
        mullvad.disconnect()
    elif how == "interface deleted":
        sh(f"ip link del {MULLVAD_IFACE}")
    else:
        mullvad.kill()


def nested_when_mullvad_drops(report, mullvad, how, guard=True):
    mullvad.connect()
    krtek = Krtek()
    krtek.path, krtek.nested_guard = "nested", guard
    krtek.up()
    flood = Flood(6, net.HOME_DEVICE4)
    time.sleep(1.5)
    since = time.time()
    drop(mullvad, how)
    client = flood.finish()
    outer, inner = carriers(since)["pp-lan1"], leaks(flood.since)
    if guard:
        report.expect(f"nested, Mullvad {how}: outer packets never go direct",
                      not outer and not inner and client["echoes"] > 50, outer_on_lan=outer, leaks=inner, client=client)
        if how == "daemon killed":
            report.note("with kernel WireGuard the tunnel outlives the daemon, so nothing dropped here",
                        last_echo_before_end=client["last_echo_before_end"])
    elif how == "disconnected":
        report.control(f"nested, Mullvad {how}, guard off", outer, outer_on_lan=outer)
    else:
        report.note(f"nested, Mullvad {how}, guard off: Mullvad's own table is the only protection", outer_on_lan=outer)
    krtek.down()
    if how == "daemon killed":
        mullvad.start()
    mullvad.disconnect()


def plain_web(since):
    """An ordinary app's web packets on the LAN, outside every tunnel."""
    return len(seen("pp-lan1", since, [f"{net.WEB4}/32", f"{net.WEB6}/128"]))


def userspace_daemon_killed(report):
    """Mullvad's tunnel inside its daemon, as with obfuscation or DAITA: killing it removes the tunnel.

    A custom relay cannot use obfuscation, so the setting that forces the same engine stands in.
    """
    mullvad = Mullvad(extra_env={"TALPID_FORCE_USERSPACE_WIREGUARD": "1"})
    for guard, table in ((True, True), (True, False), (False, True), (False, False)):
        mullvad.start()
        mullvad.connect()
        krtek = Krtek()
        krtek.path, krtek.nested_guard = "nested", guard
        krtek.up()
        home, web = Flood(8, net.HOME_DEVICE4, net.HOME_DEVICE6), Flood(8, net.WEB4, net.WEB6)
        time.sleep(1.5)
        mullvad.kill()
        since = time.time()
        time.sleep(0.5)
        gone = not sh(f"ip -br link show {MULLVAD_IFACE}", check=False)
        if not table:
            # What a daemon that starts again without a wish to connect does first.
            sh("nft delete table inet mullvad")
        client, web_client = home.finish(), web.finish()
        outer, inner, plain = carriers(since)["pp-lan1"], leaks(home.since), plain_web(since)
        name = f"GotaTun-based Mullvad killed, its table {'left' if table else 'removed'}, guard {'on' if guard else 'off'}"
        detail = dict(tunnel_gone=gone, outer_on_lan=outer, leaks=inner, plain_web_on_lan=plain, client=client)
        if guard:
            report.expect(f"{name}: nothing of home goes direct",
                          gone and not outer and not inner and client["echoes"] > 50 and client["last_echo_before_end"] > 4, **detail)
        elif not table:
            report.control(name, gone and outer, **detail)
        else:
            report.note(name, **detail)
        if guard and table:
            report.expect("Mullvad's own guarantee: its table outlives the daemon and still blocks other apps",
                          not plain and web_client["echoes"] > 50, plain_web_on_lan=plain, client=web_client)
        krtek.down()
        mullvad.stop()
        sh("nft delete table inet mullvad", check=False)


def restarted_daemon(report):
    """What the next daemon does with a killed one's protection. Upstream only, no Krtek."""
    mullvad = Mullvad(extra_env={"TALPID_FORCE_USERSPACE_WIREGUARD": "1"})
    mullvad.start()
    mullvad.connect()
    web = Flood(12, net.WEB4)
    time.sleep(1.5)
    mullvad.kill()
    since = time.time()
    time.sleep(1)
    mullvad.start_only()
    client = web.finish()
    report.expect("Mullvad's own guarantee: a killed daemon that starts again lets nothing out in between",
                  not plain_web(since) and client["echoes"] > 50, plain_web_on_lan=plain_web(since), state=mullvad.state(), client=client)
    mullvad.stop()


def run(report, mullvad):
    mullvad.connect()
    check_path(report, "direct")
    check_path(report, "nested")
    for how in ("blocked", "disconnected", "interface deleted", "daemon killed"):
        nested_when_mullvad_drops(report, mullvad, how)
    for how in ("disconnected", "blocked", "interface deleted"):
        nested_when_mullvad_drops(report, mullvad, how, guard=False)
    mullvad.stop()
    try:
        userspace_daemon_killed(report)
        restarted_daemon(report)
    finally:
        mullvad.start()
