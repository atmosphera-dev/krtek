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


# For Q12. Network A has two access points, so that one can move inside it. The other network
# offers its own name on one radio and A's name, with the same password, on another.
LAB = {
    "a1": ("pp-wifi-a", "HomeNet"), "a2": ("pp-wifi-a", "HomeNet"),
    "b": ("pp-wifi-b", "CafeNet"), "twin": ("pp-wifi-b", "HomeNet"),
}
BRIDGES = {"pp-wifi-a": "02:aa:00:00:00:01", "pp-wifi-b": "02:bb:00:00:00:01"}
RANGE6, GATEWAY6, DEVICE6, STATION6 = "fd07::/64", "fd07::1", "fd07::20", "fd07::100"


class Lab:
    """The access points of LAB, both networks bridged, and a station without a network manager."""

    def __init__(self):
        stop_supplicants()
        sh("systemctl start NetworkManager")
        sh(f"modprobe mac80211_hwsim radios={len(LAB) + 1}")
        time.sleep(1)
        radios = [radio(number) for number in range(len(LAB) + 1)]
        for name, address in BRIDGES.items():
            sh(f"ip netns add {name}")
            ns(name, "ip link set lo up")
            ns(name, f"ip link add br0 address {address} type bridge")
            for host in (GATEWAY, DEVICE):
                ns(name, f"ip addr add {host}/24 dev br0")
            for host in (GATEWAY6, DEVICE6):
                ns(name, f"ip addr add {host}/64 dev br0 nodad")
            ns(name, "ip link set br0 up")
        self.devices, self.addresses = {}, {}
        for (key, (name, ssid)), (phy, device) in zip(LAB.items(), radios):
            sh(f"nmcli device set {device} managed no", check=False)
            self.addresses[key] = sh(f"cat /sys/class/net/{device}/address")
            sh(f"iw phy {phy} set netns name {name}")
            self.devices[key] = device
            self.start_access_point(key)
        for name in BRIDGES:
            echoes = " ".join(f"--echo {host}" for host in (GATEWAY, DEVICE, GATEWAY6, DEVICE6))
            sh(f"systemd-run --quiet --collect -p NetworkNamespacePath=/run/netns/{name} --unit={name}"
               f" python3 {net.HERE}/node.py {name} {LOGS}/{name}.jsonl {echoes}")
        self.phy, self.station = radios[-1]
        self.start_station()

    def start_access_point(self, key, address=None):
        name, ssid = LAB[key]
        device = self.devices[key]
        if address:
            ns(name, f"ip link set {device} down")
            ns(name, f"ip link set {device} address {address}")
        config = net.STATE / f"ap-{key}.conf"
        config.write_text(
            f"interface={device}\nbridge=br0\ndriver=nl80211\nhw_mode=g\nchannel=1\nssid={ssid}\n"
            f"wpa=2\nwpa_key_mgmt=WPA-PSK\nrsn_pairwise=CCMP\nwpa_passphrase={PASSWORD}\n"
        )
        sh(f"systemd-run --quiet --collect -p NetworkNamespacePath=/run/netns/{name} --unit=pp-ap-{key} hostapd {config}")
        wait_for(lambda: "type AP" in ns(name, f"iw dev {device} info", check=False), 10, f"access point {key}")

    def stop_access_point(self, key):
        sh(f"systemctl stop pp-ap-{key}", check=False)

    def start_station(self):
        sh(f"nmcli device set {self.station} managed no", check=False)
        config = net.STATE / "supplicant.conf"
        networks = "".join(f'network={{\n ssid="{ssid}"\n psk="{PASSWORD}"\n disabled=1\n bgscan=""\n}}\n' for ssid in ACCESS_POINTS.values())
        config.write_text(f"ctrl_interface={net.STATE}/supplicant\n{networks}")
        sh(f"systemd-run --quiet --collect --unit=pp-supplicant wpa_supplicant -i {self.station} -c {config}")
        sh(f"ip link set {self.station} up")
        sh(f"sysctl -qw net.ipv6.conf.{self.station}.accept_ra=0")
        sh(f"ip addr replace {STATION}/24 dev {self.station}")
        sh(f"ip -6 addr replace {STATION6}/64 dev {self.station} nodad")
        wait_for(lambda: self.control("ping", check=False).endswith("PONG"), 10, "the supplicant")

    def replace_interface(self):
        """The same name on a new interface, as when a driver or iwd creates it again."""
        sh("systemctl stop pp-supplicant")
        sh(f"iw dev {self.station} del")
        sh(f"iw phy {self.phy} interface add {self.station} type managed")
        self.start_station()

    def control(self, command, check=True):
        return sh(f"wpa_cli -p {net.STATE}/supplicant -i {self.station} {command}", check)

    def associated(self, key):
        status = self.control("status", check=False).splitlines()
        return f"bssid={self.addresses[key]}" in status and "wpa_state=COMPLETED" in status

    def see(self, *keys):
        """Scan until the supplicant knows these access points."""
        def known():
            results = self.control("scan_results", check=False)
            if all(self.addresses[key] in results for key in keys):
                return True
            self.control("scan", check=False)
            time.sleep(1)
            return False
        wait_for(known, 20, f"{keys} in the scan results")

    def join(self, key):
        """Start on this access point, whichever the supplicant picks first."""
        self.see(key)
        self.control(f"select_network {list(ACCESS_POINTS.values()).index(LAB[key][1])}")
        wait_for(lambda: "wpa_state=COMPLETED" in self.control("status", check=False), 20, "any access point")
        if not self.associated(key):
            self.roam(key)

    def roam(self, key):
        """Move without leaving first. The supplicant goes where it is told, within one name."""
        self.control(f"roam {self.addresses[key]}")
        wait_for(lambda: self.associated(key), 10, f"the move to {key}")

    def close(self):
        stop_supplicants()
        for key in LAB:
            self.stop_access_point(key)
        for name in BRIDGES:
            sh(f"systemctl stop {name}", check=False)
            sh(f"ip netns del {name}", check=False)
        time.sleep(1)
        sh("modprobe -r mac80211_hwsim", check=False)
        sh("systemctl start NetworkManager", check=False)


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
