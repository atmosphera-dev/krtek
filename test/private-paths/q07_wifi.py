"""Q7: the Wi-Fi name from the kernel, whichever supplicant connects."""

import json
import time

import net
import wifi
from net import sh

QUESTION, TITLE = 7, "Wi-Fi name from nl80211"
NETWORKS = tuple(wifi.ACCESS_POINTS.values())
READER = f"python3 {net.HERE}/nl80211.py"


def check_backend(report, backend, station):
    before, station = station, wifi.use_backend(backend, station)
    if before != station:
        report.note(f"{backend} replaced the interface, so rules must follow the device, not its name", before=before, after=station)
    log = net.STATE / f"wifi-{backend}.jsonl"
    log.unlink(missing_ok=True)
    sh(f"systemd-run --quiet --collect --unit=pp-wifi-watch -p StandardOutput=file:{log} {READER} watch")
    time.sleep(1)
    try:
        for name in NETWORKS:
            wifi.join(station, name)
            read = json.loads(sh(f"setpriv --reuid=tester --regid=tester --clear-groups {READER} get"))
            report.expect(f"{backend}: {name} read from the kernel by an ordinary user", read.get(station) == name, read=read)
        sh(f"nmcli device disconnect {station}")
        time.sleep(1)
        report.expect(f"{backend}: no name after disconnecting", station not in json.loads(sh(f"{READER} get")))
        events = [json.loads(line) for line in log.read_text().splitlines()]
        path = [event["names"].get(station) for event in events]
        report.expect(f"{backend}: events carried every change", path[-1] is None and all(name in path for name in NETWORKS),
                      events=[(event["event"], event["names"].get(station)) for event in events])
    finally:
        sh("systemctl stop pp-wifi-watch", check=False)
    return station


def run(report, mullvad):
    mullvad.disconnect()
    if sh("modinfo -n mac80211_hwsim", check=False) == "":
        report.unsupported("this kernel has no mac80211_hwsim")
        return
    try:
        station = wifi.start()
        for backend in ("wpa_supplicant", "iwd"):
            station = check_backend(report, backend, station)
    finally:
        wifi.stop()
