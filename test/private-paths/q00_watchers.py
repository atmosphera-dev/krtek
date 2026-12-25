"""Q0: can the test network see a leak on the one link that no test server is on?"""

import json
import time

import net
from check import events, token
from net import sh

QUESTION, TITLE = 0, "The management link is watched"


def run(report, mullvad):
    mullvad.disconnect()
    gateway = json.loads((net.STATE / "management.json").read_text())["default"]["gateway"]
    before, since = net.management_drops(), time.time()
    sh(f"python3 {net.HERE}/probe.py udp {gateway} {token('watch')}", check=False)
    left = [event for event in events(net.MANAGEMENT, since) if event["dst"] == gateway and event["dport"] == 7]
    report.control("a packet to the management gateway is seen leaving", left, packets=len(left))
    sh(f"dig +time=1 +tries=1 {token('watch')}.corp.home @{gateway}", check=False)
    after = net.management_drops()
    asked = [event for event in events(net.MANAGEMENT, since) if event["dport"] == 53]
    report.control("a DNS query to the management resolver is stopped and counted",
                   after["dns"] > before["dns"] and not asked, counted=after["dns"] - before["dns"], left=len(asked))
    report.start_over()
