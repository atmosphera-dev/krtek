"""Q10: two GotaTun devices in one process."""

import time

import net
from check import probe
from client import BIN, HOME_IFACE, MULLVAD_MARK, Krtek, Mullvad, carrier_up, wait_for
from net import sh

QUESTION, TITLE = 10, "Second GotaTun device in one process"
PATCHED = "mullvad-daemon-second-device"


def pair(report):
    """The engine alone: one device for each server, in one process."""
    specs = [
        f"pp-first,{net.key('client-mullvad')[0]},{net.key('pp-mullvad')[1]},{net.MULLVAD_ENDPOINT}:{net.WG_PORT},{MULLVAD_MARK},1380",
        f"{HOME_IFACE},{net.key('client-home')[0]},{net.key('pp-home')[1]},{net.HOME_ENDPOINT}:{net.WG_PORT},{MULLVAD_MARK},1420",
    ]
    sh(f"systemd-run --quiet --collect --unit=pp-engine {BIN}/private-paths-engine {' '.join(specs)}")
    time.sleep(1)
    krtek = Krtek()
    krtek.configure_interface()
    sh(f"ip addr add {net.MULLVAD_CLIENT[0]}/32 dev pp-first && ip link set pp-first mtu 1380 up")
    sh(f"ip route add {net.MULLVAD_GW4}/32 dev pp-first")
    sh(f"ip route add {net.HOME_DEVICE4}/32 dev {HOME_IFACE}")
    first, second = probe("tcp", net.MULLVAD_GW4, 1_000_000), probe("tcp", net.HOME_DEVICE4, 1_000_000)
    report.expect("both devices of one process carry traffic",
                  first.get("node") == "pp-mullvad" and second.get("node") == "pp-home", first=first, second=second,
                  processes=len(sh("pgrep -f private-paths-engine").split()))
    sh("systemctl stop pp-engine")


def in_daemon(report):
    """The real daemon, patched to open a second device beside its own GotaTun tunnel."""
    spec = f"{HOME_IFACE},{net.key('client-home')[0]},{net.key('pp-home')[1]},{net.HOME_ENDPOINT}:{net.WG_PORT},{MULLVAD_MARK}"
    patched = Mullvad(PATCHED, {"TALPID_FORCE_USERSPACE_WIREGUARD": "1", "KRTEK_SECOND_DEVICE": spec})
    patched.start()
    wait_for(lambda: HOME_IFACE in sh("ip -br link"), 10, "the second device")
    krtek = Krtek()
    krtek.configure_interface()
    krtek.start_engine = lambda: None  # the daemon owns it
    krtek.up()
    krtek.follow_mullvad()
    try:
        patched.connect()
        wait_for(carrier_up, 15, "home")
        home, web = probe("tcp", net.HOME_DEVICE4, 1_000_000), probe("tcp", net.WEB4, 1_000_000)
        report.expect("the daemon carries Mullvad's tunnel and home at once",
                      home.get("node") == "pp-home" and web.get("saw") == "198.51.100.10", home=home, web=web,
                      tunnels=sh("ip -d -br link show type tun").splitlines())
        patched.cli("reconnect")
        time.sleep(1)
        patched.wait("connected")
        report.expect("home survives Mullvad's reconnect in the same process", probe("tcp", net.HOME_DEVICE4)["ok"])
    finally:
        krtek.down()
        patched.stop()


def run(report, mullvad):
    mullvad.disconnect()
    pair(report)
    if not (BIN / PATCHED).exists():
        report.note("second device inside the daemon not run: no patched daemon", expected=PATCHED)
        return
    mullvad.stop()
    try:
        in_daemon(report)
    finally:
        mullvad.start()
