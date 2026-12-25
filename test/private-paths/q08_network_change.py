"""Q8: changing networks and losing the link."""

import json
import re
import subprocess
import time

import net
import wifi
from check import Flood, leaks, probe, seen, token
from client import WITHDRAW_LOCAL, Krtek
from kernel_events import LEAVE
from net import sh

QUESTION, TITLE = 8, "Network change"
CARRIER = [f"{net.HOME_ENDPOINT}/32"]


def switch():
    """Unplugged from the first network, then on the second, which uses the same addresses."""
    net.phys(1, up=False)
    time.sleep(1)
    net.phys(2)


def suspend():
    """As after a suspend: the link is gone for a while and peers have timed out."""
    net.phys(1, up=False)
    time.sleep(20)
    net.phys(1)


def through(report, mullvad, state, path, change, seconds):
    net.phys(2, up=False)
    net.phys(1)
    time.sleep(1)
    mullvad.enter(state)
    krtek = Krtek()
    krtek.path = path
    krtek.up()
    krtek.follow_mullvad()
    flood = Flood(seconds, net.HOME_DEVICE4, net.HOME_DEVICE6)
    time.sleep(2)
    since = time.time()
    change()
    client = flood.finish()
    found = leaks(flood.since)
    direct = sum(len(seen(node, since, CARRIER, net.WG_PORT)) for node in ("pp-lan1", "pp-lan2"))
    name = f"{change.__name__}, Mullvad {state}, home {path}"
    report.expect(f"{name}: recovers by itself, nothing for home elsewhere",
                  not found and client["last_echo_before_end"] < 1 and client["longest_gap"] > 0.9,
                  leaks=found, client=client)
    if path == "nested":
        report.expect(f"{name}: outer packets never go direct", not direct, outer_on_lan=direct)
    krtek.down()


def unprotected(report):
    """Without blocking, home traffic during the change goes to the new network."""
    net.phys(2, up=False)
    net.phys(1)
    krtek = Krtek()
    krtek.unreachable = krtek.firewall = False
    krtek.up()
    flood = Flood(6, net.HOME_DEVICE4)
    time.sleep(1)
    krtek.kill_engine()
    switch()
    flood.finish()
    found = leaks(flood.since)
    report.control("engine lost during the change with blocking off", found.get("pp-lan2"), leaks=found)
    krtek.down()


# One Wi-Fi interface, two networks with the same addresses. How is A's permission ended?
WITHDRAWALS = {
    "never": "",
    "when B is connected": f'connect "{WITHDRAW_LOCAL}"',
    "at the first sign of leaving A": f'leave "{WITHDRAW_LOCAL}"',
    # Packets that already passed the firewall wait in the neighbor table for an address, and
    # B can answer. Flushing after the withdrawal drops them.
    "at the first sign of leaving A, then waiting packets flushed": f'leave "{WITHDRAW_LOCAL}; ip neigh flush dev STATION"',
    "at the first sign of leaving A, 500 ms late": f'leave "sleep 0.5; {WITHDRAW_LOCAL}"',
    "never, but only to devices known from A": "",
}
# iwd last: it removes the interface when it stops.
BACKENDS = ("wpa_supplicant", "wpa_supplicant alone", "iwd")


def only_known_devices(station):
    """Let the kernel compare each frame's destination with the devices seen while on A."""
    known = {line.split()[2] for line in sh(f"ip -4 neigh show dev {station}").splitlines() if "lladdr" in line}
    sh("nft -f -", stdin=f"""
      table netdev krtek {{
        chain leaving {{ type filter hook egress device "{station}" priority 0; policy accept;
          ip daddr {wifi.RANGE} ether daddr != {{ {", ".join(sorted(known))} }} counter drop comment "unknown device"
        }}
      }}""")


def switch_wifi(station, how):
    """Move from A to B under traffic. Returns the kernel's events and what B's device received."""
    first, second = wifi.ACCESS_POINTS.values()
    wifi.join(station, first)
    krtek = Krtek()
    krtek.local, krtek.local_ranges = [(station, wifi.RANGE)], [wifi.RANGE]
    krtek.up()
    reached = probe("tcp", wifi.DEVICE)
    if how.endswith("known from A"):
        only_known_devices(station)
    log = net.STATE / "kernel-events.jsonl"
    log.unlink(missing_ok=True)
    sh(f"systemd-run --quiet --collect --unit=pp-events -p StandardOutput=file:{log} python3 {net.HERE}/kernel_events.py {station}"
       f" {WITHDRAWALS[how].replace('STATION', station)}")
    time.sleep(0.5)
    mark, since = token("wifi"), time.time()
    sender = subprocess.Popen(["python3", str(net.HERE / "probe.py"), "stream", wifi.DEVICE, mark, "12"], stdout=subprocess.PIPE)
    time.sleep(1.5)
    wifi.join(station, second)
    sender.communicate()
    # Before anything is taken down: the open connection still retries afterwards.
    arrived = {node: seen(node, since, [f"{wifi.DEVICE}/32"]) for node in wifi.ACCESS_POINTS}
    sh("systemctl stop pp-events")
    dropped = sum(int(count) for count in re.findall(r"counter packets (\d+)", sh("nft list table netdev krtek", check=False)))
    sh("nft delete table netdev krtek", check=False)
    krtek.down()
    return reached, [json.loads(line) for line in log.read_text().splitlines()], arrived, dropped


def describe(events, arrived):
    """Everything in milliseconds after the first sign of leaving A."""
    events = sorted(events, key=lambda event: event["ts"])
    start = next(event["ts"] for event in events if event["event"] in LEAVE)
    after = lambda ts: round((ts - start) * 1000, 1)
    order = {}
    for event in events:
        if event["event"] != "ready":
            order.setdefault(event["event"] + (f" (on {event['on']})" if "on" in event else ""), after(event["ts"]))
    on_b = arrived["pp-wifi-b"]
    return {
        "events_ms": order,
        "last_at_a_ms": after(arrived["pp-wifi-a"][-1]["ts"]) if arrived["pp-wifi-a"] else None,
        "first_at_b_ms": after(on_b[0]["ts"]) if on_b else None,
        "last_at_b_ms": after(on_b[-1]["ts"]) if on_b else None,
        "udp_at_b": sum(packet["proto"] == 17 for packet in on_b),
        "tcp_at_b": sum(packet["proto"] == 6 for packet in on_b),
    }


def same_wifi_interface(report, mullvad):
    if sh("modinfo -n mac80211_hwsim", check=False) == "":
        report.note("Wi-Fi switch not run: this kernel has no mac80211_hwsim")
        return
    mullvad.connect()
    try:
        station = wifi.start()
        for backend in BACKENDS:
            station = wifi.use_backend(backend, station)
            for how in WITHDRAWALS:
                reached, events, arrived, dropped = switch_wifi(station, how)
                found = describe(events, arrived)
                name = f"{backend}, one Wi-Fi interface moves from A to B, permission withdrawn {how}"
                on_b = found["udp_at_b"] + found["tcp_at_b"]
                if how == "never":
                    report.control(name, reached.get("node") == "pp-wifi-a" and found["udp_at_b"] and found["tcp_at_b"], **found)
                elif WITHDRAWALS[how]:
                    # A race against the association with B: measured, not promised.
                    report.note(name, leaked=on_b, **found)
                else:
                    report.expect(f"{name}: nothing reaches B's device, and the rule's counter shows that it was the reason",
                                  reached.get("node") == "pp-wifi-a" and arrived["pp-wifi-a"] and not on_b and dropped,
                                  dropped=dropped, **found)
    finally:
        wifi.stop()


def run(report, mullvad):
    try:
        for state, path in (("disconnected", "direct"), ("connected", "direct"), ("connected", "nested")):
            through(report, mullvad, state, path, switch, 60 if state == "connected" else 20)
            through(report, mullvad, state, path, suspend, 80 if state == "connected" else 40)
        mullvad.disconnect()
        unprotected(report)
        same_wifi_interface(report, mullvad)
    finally:
        mullvad.disconnect()
        net.phys(2, up=False)
        net.phys(1)
