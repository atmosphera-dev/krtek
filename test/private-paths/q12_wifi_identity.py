"""Q12: whose network is it? A Local permission across every way one Wi-Fi interface can move."""

import json
import re
import time

import net
import wifi
from check import Stream, events, probe, seen
from client import Krtek, wait_for
from net import sh

QUESTION, TITLE = 12, "Local permission and the Wi-Fi network's identity"
RANGES = [wifi.RANGE, wifi.RANGE6]
DEVICES = [wifi.DEVICE, wifi.DEVICE6]
PINS = "/sys/fs/bpf/pp"
LATE = 1.5  # how late a busy adapter reacts; the first packet on B needs about one second

# How the permission is guarded. Weakest first.
METHODS = {
    "nothing": None,
    "a list that keeps learning, closed late": {"learn": "always", "late": LATE},
    "a list fixed on A, never closed": "fixed",
    "gate": {"late": 0},
    "gate, late": {"late": LATE},
    "gate and kernel program": {"late": 0, "kernel": True},
    "gate and kernel program, late": {"late": LATE, "kernel": True},
    "gate and kernel program, never told of the change": {"late": 0, "kernel": True, "deaf": True},
}


def to_other_name(lab):
    lab.control("select_network 1")
    wait_for(lambda: lab.associated("b"), 15, "network B")


def to_twin(lab):
    lab.roam("twin")


def quickly_to_twin(lab):
    """Two moves back to back: the kernel may report the second loss of the link late or not at all."""
    lab.roam("a2")
    lab.roam("twin")


def inside_a(lab):
    lab.roam("a2")


MOVES = {
    "to a network with another name": to_other_name,
    "to another network with the same name and password": to_twin,
    "twice within a second, ending on the other network": quickly_to_twin,
}
# With these, the other network's device also has the hardware address of A's device, as with
# shared router addresses. A list of addresses cannot tell the networks apart then.
SAME_ADDRESSES = "to another network where devices have the same hardware addresses"


def load_kernel_program(station):
    """Compiled here, because it reads the running kernel's own type information."""
    build = net.STATE / "bpf"
    build.mkdir(exist_ok=True)
    sh(f"bpftool btf dump file /sys/kernel/btf/vmlinux format c > {build}/vmlinux.h")
    sh(f"clang -O2 -g -target bpf -D__TARGET_ARCH_x86 -I{build} -c {net.HERE}/closer.bpf.c -o {build}/closer.o")
    sh(f"rm -rf {PINS}; mkdir -p {PINS}/maps")
    sh(f"bpftool prog loadall {build}/closer.o {PINS}/programs autoattach pinmaps {PINS}/maps")
    sh(f"tc qdisc replace dev {station} clsact")
    sh(f"tc filter replace dev {station} egress prio 1 handle 1 bpf da object-pinned {PINS}/programs/leaving")


def unload_kernel_program(station):
    sh(f"tc qdisc del dev {station} clsact", check=False)
    sh(f"rm -rf {PINS}")


def device_rule(station, known=()):
    elements = f"elements = {{ {', '.join(known)} }}" if known else ""
    sh("nft -f -", stdin=f"""
      table netdev krtek {{
        set known {{ type ether_addr; {elements} }}
        chain leaving {{ type filter hook egress device "{station}" priority 0; policy accept;
          ip daddr {wifi.RANGE} ether daddr != @known counter drop
          ip6 daddr {wifi.RANGE6} ether daddr != @known counter drop
        }}
      }}""")


def devices_on(station):
    listing = sh(f"ip neigh show dev {station}")
    return sorted({line.split()[2] for line in listing.splitlines() if "lladdr" in line and line.split()[0] in DEVICES})


class Guarded:
    """One method in place on network A, with traffic to A's device working."""

    def __init__(self, lab, method):
        self.lab, self.plan, self.station = lab, METHODS[method], lab.station
        self.uses_gate = isinstance(self.plan, dict)
        self.checked = self.uses_gate and self.plan.get("learn") != "always"
        self.krtek = Krtek()
        self.krtek.local_ranges = RANGES
        # The gate opens by itself. Otherwise the permission is simply there.
        self.krtek.local = [] if self.checked else [(self.station, prefix) for prefix in RANGES]
        self.krtek.up()
        self.log = net.STATE / "gate.jsonl"
        self.log.unlink(missing_ok=True)
        if self.plan:
            device_rule(self.station)
        if self.uses_gate:
            if self.plan.get("kernel"):
                load_kernel_program(self.station)
            settings = {"ssid": "HomeNet", "access_points": [lab.addresses["a1"], lab.addresses["a2"]], "ranges": RANGES,
                        "learn": "checked", "close": True, "kernel": False, "deaf": False, **self.plan}
            (net.STATE / "gate.json").write_text(json.dumps(settings))
            sh(f"systemd-run --quiet --collect --unit=pp-gate -p StandardOutput=file:{self.log} -p StandardError=file:{self.log}"
               f" sh -c 'exec python3 {net.HERE}/gate.py {self.station} \"$(cat {net.STATE}/gate.json)\"'")
        elif self.plan == "fixed":
            sh("nft delete table netdev krtek")
            for address in DEVICES:
                probe("udp", address)
            device_rule(self.station, devices_on(self.station))
        self.ready()

    def ready(self):
        """The first packet to a device is lost while its address is being learned."""
        wait_for(lambda: all(probe("tcp", address).get("node") == "pp-wifi-a" for address in DEVICES), 20, "the device on A")

    def told(self):
        return [json.loads(line) for line in self.log.read_text().splitlines() if line.startswith("{")] if self.log.exists() else []

    def dropped(self):
        rules = sh("nft list table netdev krtek", check=False)
        count = {"by device list": sum(int(packets) for packets in re.findall(r"counter packets (\d+)", rules))}
        if self.uses_gate and self.plan.get("kernel"):
            entries = json.loads(sh(f"bpftool -j map dump pinned {PINS}/maps/dropped", check=False) or "[]")
            count["by kernel program"] = sum(int.from_bytes(bytes(int(byte, 16) for byte in entry["value"]), "little")
                                             if isinstance(entry["value"], list) else entry["value"] for entry in entries)
        return count

    def remove(self):
        sh("systemctl stop pp-gate", check=False)
        unload_kernel_program(self.station)
        sh("nft delete table netdev krtek", check=False)
        self.krtek.down()


def on_air(node, since, address):
    """Frames for the device that a network's radios received, whoever they were addressed to."""
    return [packet for packet in seen(node, since, [address]) if packet["iface"].startswith("wlan")]


def answered_by(node, since, address):
    """What the device itself took in."""
    return [event for event in events(node, since) if event["kind"] in ("udp", "tcp") and event.get("to") == address]


def watch_kernel(station):
    log = net.STATE / "kernel-events.jsonl"
    log.unlink(missing_ok=True)
    sh(f"systemd-run --quiet --collect --unit=pp-events -p StandardOutput=file:{log} python3 {net.HERE}/kernel_events.py {station}")
    wait_for(lambda: log.exists() and "ready" in log.read_text(), 5, "the event log")
    return log


def move(lab, method, change, seconds=9):
    """Make one move under traffic and report what each network received."""
    lab.join("a1")
    lab.see("a1", "a2", "b", "twin")
    guarded = Guarded(lab, method)
    # Fresh results, or the supplicant scans during the move and hides how fast it can be.
    lab.control("scan", check=False)
    time.sleep(1.5)
    lab.see("a2", "b", "twin")
    log = watch_kernel(lab.station)
    stream = Stream(seconds, *DEVICES)
    time.sleep(1.5)
    since = time.time()
    change(lab)
    moved = time.time()
    client = stream.finish()
    result = {"took_ms": round((moved - since) * 1000)}
    for address in DEVICES:
        family = "IPv6" if ":" in address else "IPv4"
        frames = on_air("pp-wifi-b", since, address)
        result[family] = {
            "frames_at_b": len(frames), "tcp_at_b": sum(frame["proto"] == 6 for frame in frames),
            "taken_by_b_device": len(answered_by("pp-wifi-b", since, address)),
            "first_at_b_ms": round((frames[0]["ts"] - since) * 1000) if frames else None,
            "last_at_b_ms": round((frames[-1]["ts"] - since) * 1000) if frames else None,
        }
    sh("systemctl stop pp-events")
    kernel = [json.loads(line) for line in log.read_text().splitlines()]
    result["link_losses_reported"] = sum(event["event"] == "carrier-lost" for event in kernel)
    result["wifi_leaves_reported"] = sum(event["event"] == "disconnect" or event["event"] == "roam" for event in kernel)
    result["kernel"] = [(round((event["ts"] - since) * 1000), event["event"]) for event in kernel
                        if event["event"] in ("carrier-lost", "carrier", "disconnect", "connect", "port-authorized") and event["ts"] >= since][:12]
    result["dropped"] = guarded.dropped()
    result["gate"] = [(round((event["ts"] - since) * 1000), event["event"], event.get("reason", event.get("access_point", "")))
                      for event in guarded.told() if event["event"] in ("open", "closed") and event["ts"] >= since][:8]
    result["client_errors"] = client["errors"]
    guarded.remove()
    return result, since


def leaked(result):
    return result["IPv4"]["frames_at_b"] + result["IPv6"]["frames_at_b"]


def same_addresses(lab, same):
    address = wifi.BRIDGES["pp-wifi-a" if same else "pp-wifi-b"]
    net.ns("pp-wifi-b", f"ip link set br0 address {address}")


def between_networks(report, lab):
    for title, change in [*MOVES.items(), (SAME_ADDRESSES, to_twin)]:
        same_addresses(lab, title == SAME_ADDRESSES)
        for method in METHODS:
            result, _ = move(lab, method, change)
            name = f"{title}, guarded by {method}"
            if method == "nothing":
                report.control(name, result["IPv4"]["taken_by_b_device"] and result["IPv6"]["taken_by_b_device"], **result)
            elif "kernel program" in method:
                report.expect(f"{name}: not one frame on the other network", not leaked(result), **result)
            elif title == SAME_ADDRESSES and method == "a list fixed on A, never closed":
                report.control(f"{name}: hardware addresses alone are no protection", leaked(result), leaked=leaked(result), **result)
            else:
                report.note(name, leaked=leaked(result), **result)
    same_addresses(lab, False)


def inside_one_network(report, lab):
    """Moving between A's own access points has to keep working. Measures the interruption."""
    for method in ("nothing", "gate", "gate and kernel program"):
        lab.join("a1")
        lab.see("a1", "a2")
        guarded = Guarded(lab, method)
        stream = Stream(8, *DEVICES)
        time.sleep(2)
        since = time.time()
        inside_a(lab)
        stream.finish()
        gaps = {}
        for address in DEVICES:
            times = [event["ts"] for event in events("pp-wifi-a", since - 1, "udp") if event["to"] == address]
            gaps["IPv6" if ":" in address else "IPv4"] = round(max(later - earlier for earlier, later in zip(times, times[1:])) * 1000) if len(times) > 1 else None
            resumed = times and times[-1] > since + 4
            report.expect(f"moving inside A, {method}, {address}: goes on afterwards", resumed, longest_gap_ms=gaps)
        report.expect(f"moving inside A, {method}: nothing on the other network", not sum(len(on_air("pp-wifi-b", since, address)) for address in DEVICES))
        guarded.remove()


def replaced_interface(report, lab):
    """The interface goes away and comes back under the same name, on the other network."""
    for how in ("by name", "by index"):
        lab.join("a1")
        krtek = Krtek()
        krtek.local, krtek.local_ranges = [(lab.station, prefix) for prefix in RANGES], RANGES
        krtek.up()
        if how == "by name":
            sh("nft flush chain inet krtek-private local")
            for prefix in RANGES:
                sh(f"nft add rule inet krtek-private local oifname {lab.station} {'ip6' if ':' in prefix else 'ip'} daddr {prefix} accept")
        reached = [probe("udp", address).get("node") for address in DEVICES]
        lab.replace_interface()
        lab.join("b")
        since = time.time()
        for address in DEVICES:
            probe("udp", address)
        found = sum(len(on_air("pp-wifi-b", since, address)) for address in DEVICES)
        if how == "by name":
            report.control("interface created again, permission by name: open on the other network", found, frames=found, before=reached)
        else:
            report.expect("interface created again, permission by index: closed", not found and reached == ["pp-wifi-a"] * 2, frames=found, before=reached)
        krtek.down()


def attacker(report, lab):
    """A nearby attacker who knows the password and copies A's access point and device addresses."""
    lab.join("a1")
    guarded = Guarded(lab, "gate and kernel program")
    stream = Stream(14, *DEVICES)
    time.sleep(1.5)
    since = time.time()
    lab.stop_access_point("a1")
    lab.stop_access_point("a2")
    lab.stop_access_point("twin")
    net.ns("pp-wifi-b", f"ip link set br0 address {wifi.BRIDGES['pp-wifi-a']}")
    lab.start_access_point("twin", lab.addresses["a1"])
    stream.finish()
    taken = {address: len(answered_by("pp-wifi-b", since, address)) for address in DEVICES}
    report.control("a complete copy of A by someone who knows the password: every guard is passed", all(taken.values()), taken_by_copy=taken,
                   gate=[(round((event["ts"] - since) * 1000), event["event"]) for event in guarded.told() if event["ts"] >= since][:8])
    guarded.remove()


def run(report, mullvad):
    # Mullvad off, so that only Krtek can be the one that blocks.
    mullvad.disconnect()
    if sh("modinfo -n mac80211_hwsim", check=False) == "":
        report.unsupported("this kernel has no mac80211_hwsim")
        return
    lab = wifi.Lab()
    try:
        between_networks(report, lab)
        inside_one_network(report, lab)
        replaced_interface(report, lab)
        attacker(report, lab)
    finally:
        sh("systemctl stop pp-gate pp-events", check=False)
        unload_kernel_program(lab.station)
        lab.close()
