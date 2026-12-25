"""Two simulated Wi-Fi networks with the same addresses, and one station."""

import pathlib
import time

import net
from client import wait_for
from net import LOGS, ns, sh

# Namespace -> network name. Both use the same range, gateway and device address.
ACCESS_POINTS = {"pp-wifi-a": "HomeNet", "pp-wifi-b": "CafeNet"}
RANGE, GATEWAY, DEVICE, STATION = "192.168.7.0/24", "192.168.7.1", "192.168.7.20", "192.168.7.100"
PASSWORD = "private-paths"
NM_CONF = pathlib.Path("/etc/NetworkManager/conf.d/91-private-paths-wifi.conf")


def radio(number):
    root = sorted(pathlib.Path("/sys/class/mac80211_hwsim").glob("hwsim*"))[number]
    return next((root / "ieee80211").iterdir()).name, next((root / "net").iterdir()).name


def start():
    """Return the station's interface."""
    stop_supplicants()
    sh("systemctl start NetworkManager")
    sh(f"modprobe mac80211_hwsim radios={len(ACCESS_POINTS) + 1}")
    time.sleep(1)
    radios = [radio(number) for number in range(len(ACCESS_POINTS) + 1)]
    for (name, ssid), (phy, device) in zip(ACCESS_POINTS.items(), radios):
        sh(f"nmcli device set {device} managed no", check=False)
        sh(f"ip netns add {name}")
        sh(f"iw phy {phy} set netns name {name}")
        ns(name, "ip link set lo up")
        config = net.STATE / f"{name}.conf"
        config.write_text(
            f"interface={device}\ndriver=nl80211\nhw_mode=g\nchannel=1\nssid={ssid}\n"
            f"wpa=2\nwpa_key_mgmt=WPA-PSK\nrsn_pairwise=CCMP\nwpa_passphrase={PASSWORD}\n"
        )
        run_in = f"systemd-run --quiet --collect -p NetworkNamespacePath=/run/netns/{name}"
        sh(f"{run_in} --unit={name}-ap hostapd {config}")
        wait_for(lambda: "type AP" in ns(name, "iw dev"), 10, f"the access point of {ssid}")
        for address in (GATEWAY, DEVICE):
            ns(name, f"ip addr add {address}/24 dev {device}")
        time.sleep(0.5)
        sh(f"{run_in} --unit={name} python3 {net.HERE}/node.py {name} {LOGS}/{name}.jsonl --echo {GATEWAY} --echo {DEVICE}")
    return radios[-1][1]


def stop_supplicants():
    """NetworkManager first: it starts its supplicant again over D-Bus. A leftover iwd
    would also take down the access points' radios, which it saw before they moved."""
    for unit in ("NetworkManager", "pp-supplicant", "iwd", "wpa_supplicant"):
        sh(f"systemctl stop {unit}", check=False)


def stop():
    for ssid in ACCESS_POINTS.values():
        sh(f"nmcli connection delete pp-{ssid}", check=False)
    NM_CONF.unlink(missing_ok=True)
    stop_supplicants()
    for name in ACCESS_POINTS:
        sh(f"systemctl stop {name} {name}-ap", check=False)
        sh(f"ip netns del {name}", check=False)
    time.sleep(1)
    sh("modprobe -r mac80211_hwsim", check=False)
    sh("systemctl start NetworkManager", check=False)


def station_interface():
    """iwd removes the interface it finds and creates its own, with another name."""
    for path in pathlib.Path("/sys/class/net").glob("wlan*"):
        if "type managed" in sh(f"iw dev {path.name} info", check=False):
            return path.name
    return ""


def use_backend(backend, station):
    """Start `backend` and return the station's interface, which may be a new one.

    "wpa_supplicant alone" is a machine without a network manager: the address is
    set once and stays on the interface, whatever network it is on.
    """
    sh(f"nmcli device disconnect {station}", check=False)
    stop_supplicants()
    NM_CONF.write_text(f"[device]\nwifi.backend={backend.split()[0]}\nwifi.scan-rand-mac-address=no\n")
    if backend.endswith("alone"):
        sh("systemctl start NetworkManager")
        supplicant_alone(station)
        return station
    sh(f"systemctl restart {backend}")
    sh("systemctl start NetworkManager")
    wait_for(lambda: f"{station_interface()}:disconnected" in sh("nmcli -t -f DEVICE,STATE device", check=False), 30, "the Wi-Fi device")
    station = station_interface()
    for ssid in ACCESS_POINTS.values():
        sh(f"nmcli connection delete pp-{ssid}", check=False)
        sh(
            f"nmcli connection add type wifi con-name pp-{ssid} ifname {station} ssid {ssid} autoconnect no"
            f" wifi-sec.key-mgmt wpa-psk wifi-sec.psk {PASSWORD} ipv4.method manual ipv4.addresses {STATION}/24"
            f" ipv4.never-default yes ipv6.method disabled"
        )
    return station


def supplicant_alone(station):
    sh(f"nmcli device set {station} managed no")
    config = net.STATE / "supplicant.conf"
    networks = "".join(f'network={{\n ssid="{ssid}"\n psk="{PASSWORD}"\n disabled=1\n}}\n' for ssid in ACCESS_POINTS.values())
    config.write_text(f"ctrl_interface={net.STATE}/supplicant\n{networks}")
    sh(f"systemd-run --quiet --collect --unit=pp-supplicant wpa_supplicant -i {station} -c {config}")
    sh(f"ip link set {station} up")
    sh(f"ip addr replace {STATION}/24 dev {station}")
    time.sleep(1)


def join(station, ssid):
    """Connect as a user would, retrying while the network is not in the scan results yet."""
    if sh("systemctl is-active pp-supplicant", check=False) == "active":
        control = f"wpa_cli -p {net.STATE}/supplicant -i {station}"
        sh(f"{control} select_network {list(ACCESS_POINTS.values()).index(ssid)}")
        wait_for(lambda: {f"ssid={ssid}", "wpa_state=COMPLETED"} <= set(sh(f"{control} status").splitlines()), 20, ssid)
        return
    for _ in range(5):
        sh(f"nmcli device wifi rescan ifname {station}", check=False)
        time.sleep(1.5)
        answer = sh(f"nmcli --wait 20 connection up pp-{ssid} 2>&1", check=False)
        if f"{station}:connected:pp-{ssid}" in sh("nmcli -t -f DEVICE,STATE,CONNECTION device"):
            return
    raise RuntimeError(f"could not join {ssid}: {answer}")
