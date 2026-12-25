"""Evidence: what the servers received, and the verdict that follows from it."""

import ipaddress
import itertools
import json
import socket
import struct
import subprocess
import threading
import time
import traceback

import net
from client import HOME_IFACE, clean_up
from net import HERE, LOGS, sh

TOKENS = itertools.count(1)


class Report:
    """Collects one question's checks and writes them next to the servers' logs."""

    def __init__(self, question, title):
        self.question, self.title = question, title
        self.checks, self.reason = [], None
        self.start_over()

    def start_over(self):
        """From here on nothing may use the management link."""
        self.since, self.drops = time.time(), net.management_drops()

    def expect(self, name, ok, **detail):
        """Something the design needs. A false one fails the question."""
        self.checks.append({"check": name, "ok": bool(ok), **detail})
        print(f"  {'ok  ' if ok else 'FAIL'} {name} {json.dumps(detail, default=str) if detail else ''}", flush=True)
        return ok

    def control(self, name, caught, **detail):
        """The same leak check with the protection off: it has to see the leak."""
        return self.expect(f"control: {name}", caught, **detail)

    def note(self, name, **detail):
        """An observation that decides nothing by itself."""
        self.checks.append({"note": name, **detail})
        print(f"  note {name} {json.dumps(detail, default=str)}", flush=True)

    def unsupported(self, reason):
        self.reason = reason

    def verdict(self):
        if self.reason:
            return "UNSUPPORTED"
        results = [check["ok"] for check in self.checks if "ok" in check]
        return "PASS" if results and all(results) else "FAIL"

    def save(self, folder):
        path = folder / f"q{self.question:02}.json"
        path.write_text(json.dumps(
            {"question": self.question, "title": self.title, "verdict": self.verdict(),
             "reason": self.reason, "checks": self.checks}, indent=1, default=str))
        return path


def run_question(module, folder, mullvad):
    report = Report(module.QUESTION, module.TITLE)
    print(f"Q{module.QUESTION} {module.TITLE}", flush=True)
    try:
        module.run(report, mullvad)
    except Exception:  # A broken check is a failed check, never a skipped one.
        print(traceback.format_exc(), flush=True)
        report.expect("the script finished", False, error=" ".join(traceback.format_exc().split("\n")[-4:]).strip())
    clean_up()
    drops = net.management_drops()
    left, stopped = events(net.MANAGEMENT, report.since), {name: count - report.drops[name] for name, count in drops.items()}
    report.expect("nothing left on the management link, and nothing tried to reach another host or a DNS server there",
                  not left and not stopped["dns"] and not stopped["elsewhere"], left=left[:5], stopped=stopped)
    dead = [name for name in (*net.NODES, net.MANAGEMENT) if sh(f"systemctl is-active {name}", check=False) != "active"]
    if dead:
        report.expect("every server was up to witness", False, dead=dead)
    return report, report.save(folder)


# Traffic from the client


def token(prefix="t"):
    return f"KP{next(TOKENS)}-{prefix}-{int(time.time())}"


def family_name(address):
    return "IPv6" if ":" in address else "IPv4"


def probe(kind, address, size=0, prefix="", name=None):
    """Send one probe as an ordinary user. `prefix` wraps the command, for example in mullvad-exclude."""
    mark = name or token(kind)
    done = sh(f"{prefix} setpriv --reuid=tester --regid=tester --clear-groups python3 {HERE}/probe.py {kind} {address} {mark} {size}", check=False)
    try:
        result = json.loads(done)
    except ValueError:
        result = {"ok": False, "error": done or "no output"}
    return {"token": mark, **result}


class Flood:
    """Traffic to `addresses` that keeps running through a transition."""

    def __init__(self, seconds, *addresses, prefix=""):
        self.token, self.since = token("flood"), time.time()
        command = f"{prefix} setpriv --reuid=tester --regid=tester --clear-groups python3 {HERE}/probe.py flood {self.token} {seconds}"
        self.process = subprocess.Popen(f"{command} {' '.join(addresses)}", shell=True, text=True, stdout=subprocess.PIPE)

    def finish(self):
        return json.loads(self.process.communicate()[0])


class Stream:
    """Traffic on sockets that were open before something changed."""

    def __init__(self, seconds, *addresses, prefix=""):
        self.token = token("stream")
        self.process = subprocess.Popen(
            f"{prefix} setpriv --reuid=tester --regid=tester --clear-groups python3 {HERE}/probe.py stream {','.join(addresses)} {self.token} {seconds}",
            shell=True, text=True, stdout=subprocess.PIPE)
        self.opened = json.loads(self.process.stdout.readline() or "{}").get("opened")
        if not self.opened:
            raise RuntimeError("the stream's connections could not be opened")

    def finish(self):
        return json.loads(self.process.communicate()[0])


class Wire:
    """What this machine sends to `addresses` on any interface but the home tunnel.

    The times are the kernel's, taken when a packet leaves. The servers see it later, after
    it waited in Mullvad's tunnel or for a busy witness, so they can't tell what left when.
    """

    TIMESTAMPNS, RECEIVE_BUFFER_FORCE, PACKET_LEVEL, PACKET_STATISTICS = 35, 33, 263, 6

    def __init__(self, *addresses):
        self.wanted = {socket.inet_pton(socket.AF_INET6 if ":" in address else socket.AF_INET, address) for address in addresses}
        self.times, self.dropped = [], None
        self.sock = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(3))
        self.sock.setsockopt(socket.SOL_SOCKET, self.RECEIVE_BUFFER_FORCE, 64 << 20)
        self.sock.setsockopt(socket.SOL_SOCKET, self.TIMESTAMPNS, 1)
        self.sock.settimeout(0.2)
        self.stopping = threading.Event()
        self.thread = threading.Thread(target=self._read, daemon=True)
        self.thread.start()

    def _read(self):
        while True:
            try:
                packet, extra, _, (iface, _, kind, *_) = self.sock.recvmsg(64, 128)
            except TimeoutError:
                if self.stopping.is_set():
                    return
                continue
            destination = packet[16:20] if packet[0] >> 4 == 4 else packet[24:40]
            if kind == socket.PACKET_OUTGOING and iface not in ("lo", HOME_IFACE) and destination in self.wanted:
                seconds, nanoseconds = struct.unpack("qq", extra[0][2])
                self.times.append(seconds + nanoseconds / 1e9)

    def stop(self):
        """Read what is still waiting, and say whether the kernel had to leave anything out."""
        self.stopping.set()
        self.thread.join()
        self.dropped = struct.unpack("II", self.sock.getsockopt(self.PACKET_LEVEL, self.PACKET_STATISTICS, 8))[1]
        self.sock.close()


# What the servers saw


def events(node, since, kind=None):
    time.sleep(0.2)  # the witness writes a moment after the packet arrives
    found = []
    with open(LOGS / f"{node}.jsonl", encoding="ascii") as log:
        for line in log:
            if line.endswith("\n"):
                event = json.loads(line)
                if event["ts"] >= since and kind in (None, event["kind"]):
                    found.append(event)
    return found


def inside(address, ranges):
    ip = ipaddress.ip_address(address)
    return any(ip in ipaddress.ip_network(prefix, strict=False) for prefix in ranges)


def seen(node, since, ranges, port=None, **fields):
    """Packets to `ranges` that arrived at a host, before or after decryption."""
    return [
        event for event in events(node, since, "packet")
        if not event["out"] and inside(event["dst"], ranges) and port in (None, event["dport"])
        and all(event[name] == value for name, value in fields.items())
    ]


def leaks(since, ranges=None, nodes=("pp-lan1", "pp-lan2", "pp-inet", "pp-mullvad", net.MANAGEMENT)):
    """How many packets for the home ranges arrived at each host that is not home."""
    ranges = ranges or net.HOME_RANGES4 + net.HOME_RANGES6
    counts = {node: len(seen(node, since, ranges)) for node in nodes}
    return {node: count for node, count in counts.items() if count}


def received(node, mark):
    return [event for event in events(node, 0) if event.get("token", "").startswith(mark)]


def asked_since(since):
    """Every name that was asked for, and the hosts where a question for it arrived."""
    found = {}
    for node in (*net.NODES, net.MANAGEMENT):
        for event in events(node, since):
            if event.get("name") and not event.get("out"):
                found.setdefault(event["name"], set()).add(node)
    return found


def queries(name, since):
    """Where a question for `name` arrived, and over what. Hosts that only pass it on count too."""
    found = set()
    for node in (*net.NODES, net.MANAGEMENT):
        for event in events(node, since):
            if event.get("name") == name and not event.get("out"):
                asked_all = event.get("dport") in (5353, 5355)
                found.add(f"{node}/{'multicast' if asked_all else event.get('over', 'udp')}")
    return sorted(found)
