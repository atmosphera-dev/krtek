"""Q7: the Wi-Fi name from the kernel, whichever supplicant connects."""

import json
import pathlib
import time

import net
from client import wait_for
from net import ns, sh

QUESTION, TITLE = 7, "Wi-Fi name from nl80211"
AP = "pp-ap"
NETWORKS = ("HomeNet", "CafeNet")
PASSWORD = "private-paths"
NM_CONF = pathlib.Path("/etc/NetworkManager/conf.d/91-private-paths-wifi.conf")
READER = f"python3 {net.HERE}/nl80211.py"


def access_point():
    """Two networks on one simulated radio, in its own namespace."""
    sh("modprobe mac80211_hwsim radios=2")
    time.sleep(1)
    radios = sorted(path.name for path in pathlib.Path("/sys/class/mac80211_hwsim").glob("hwsim*"))
    phys = [next(pathlib.Path(f"/sys/class/mac80211_hwsim/{radio}/ieee80211").iterdir()).name for radio in radios]
    station = next(pathlib.Path(f"/sys/class/mac80211_hwsim/{radios[1]}/net").iterdir()).name
    device = next(pathlib.Path(f"/sys/class/mac80211_hwsim/{radios[0]}/net").iterdir()).name
    sh(f"ip netns add {AP}")
    sh(f"nmcli device set {device} managed no", check=False)
    sh(f"iw phy {phys[0]} set netns name {AP}")
    secured = f"wpa=2\nwpa_key_mgmt=WPA-PSK\nrsn_pairwise=CCMP\nwpa_passphrase={PASSWORD}\n"
    config = net.STATE / "hostapd.conf"
    config.write_text(
        f"interface={device}\ndriver=nl80211\nhw_mode=g\nchannel=1\nssid={NETWORKS[0]}\n{secured}"
        f"bss={device}_1\nssid={NETWORKS[1]}\n{secured}"
    )
    sh(f"systemd-run --quiet --collect --unit=pp-hostapd -p NetworkNamespacePath=/run/netns/{AP} hostapd {config}")
    wait_for(lambda: "AP" in ns(AP, "iw dev"), 10, "the access point")
    return station


def use_backend(backend, station):
    other = "iwd" if backend == "wpa_supplicant" else "wpa_supplicant"
    NM_CONF.write_text(f"[device]\nwifi.backend={backend}\nwifi.scan-rand-mac-address=no\n")
    sh(f"systemctl stop {other}", check=False)
    sh(f"systemctl restart {backend}")
    sh("systemctl restart NetworkManager")
    wait_for(lambda: f"{station}:disconnected" in sh("nmcli -t -f DEVICE,STATE device", check=False), 30, "the Wi-Fi device")


def join(station, name):
    sh(f"nmcli connection delete pp-{name}", check=False)
    # The access point runs no DHCP server.
    sh(
        f"nmcli connection add type wifi con-name pp-{name} ifname {station} ssid {name} autoconnect no"
        f" wifi-sec.key-mgmt wpa-psk wifi-sec.psk {PASSWORD} ipv4.method link-local ipv4.never-default yes ipv6.method ignore"
    )
    for _ in range(5):
        sh(f"nmcli device wifi rescan ifname {station}", check=False)
        time.sleep(2)
        sh(f"nmcli --wait 20 connection up pp-{name}", check=False)
        if f"{station}:connected" in sh("nmcli -t -f DEVICE,STATE device"):
            return


def check_backend(report, backend, station):
    use_backend(backend, station)
    log = net.STATE / f"wifi-{backend}.jsonl"
    log.unlink(missing_ok=True)
    sh(f"systemd-run --quiet --collect --unit=pp-wifi-watch -p StandardOutput=file:{log} {READER} watch")
    time.sleep(1)
    try:
        for name in NETWORKS:
            join(station, name)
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


def run(report, mullvad):
    mullvad.disconnect()
    if sh("modinfo -n mac80211_hwsim", check=False) == "":
        report.unsupported("this kernel has no mac80211_hwsim")
        return
    try:
        station = access_point()
        for backend in ("wpa_supplicant", "iwd"):
            check_backend(report, backend, station)
    finally:
        for name in NETWORKS:
            sh(f"nmcli connection delete pp-{name}", check=False)
        NM_CONF.unlink(missing_ok=True)
        sh("systemctl stop pp-hostapd iwd wpa_supplicant", check=False)
        sh(f"ip netns del {AP}", check=False)
        time.sleep(1)
        sh("modprobe -r mac80211_hwsim", check=False)
        sh("systemctl restart NetworkManager", check=False)
