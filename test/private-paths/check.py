"""Evidence: what the servers received, and the verdict that follows from it."""

import ipaddress
import itertools
import json
import subprocess
import time
import traceback

import net
from client import clean_up
from net import HERE, LOGS, sh

TOKENS = itertools.count(1)


class Report:
    """Collects one question's checks and writes them next to the servers' logs."""

    def __init__(self, question, title):
        self.question, self.title = question, title
        self.checks, self.reason = [], None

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
        report.expect("the script finished", False, error=traceback.format_exc().splitlines()[-1])
    clean_up()
    dead = [name for name in net.NODES if sh(f"systemctl is-active {name}", check=False) != "active"]
    if dead:
        report.expect("every server was up to witness", False, dead=dead)
    return report, report.save(folder)


# Traffic from the client


def token(prefix="t"):
    return f"KP{next(TOKENS)}-{prefix}-{int(time.time())}"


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
    return any(ip in ipaddress.ip_network(prefix) for prefix in ranges)


def seen(node, since, ranges, port=None, **fields):
    """Packets to `ranges` that arrived at a host, before or after decryption."""
    return [
        event for event in events(node, since, "packet")
        if not event["out"] and inside(event["dst"], ranges) and port in (None, event["dport"])
        and all(event[name] == value for name, value in fields.items())
    ]


def leaks(since, ranges=None, nodes=("pp-lan1", "pp-lan2", "pp-inet", "pp-mullvad")):
    """How many packets for the home ranges arrived at each host that is not home."""
    ranges = ranges or net.HOME_RANGES4 + net.HOME_RANGES6
    counts = {node: len(seen(node, since, ranges)) for node in nodes}
    return {node: count for node, count in counts.items() if count}


def received(node, mark):
    return [event for event in events(node, 0) if event.get("token", "").startswith(mark)]


def queries(name, since):
    """Which DNS servers were asked for `name`, and over what."""
    found = set()
    for node in net.NODES:
        for event in events(node, since, "dns"):
            if event["name"] == name:
                found.add(f"{node}/{event['over']}")
    return sorted(found)
