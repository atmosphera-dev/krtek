"""Q5: Local rules by interface and range, with Mullvad's local sharing off."""

import time

import net
from check import probe, received, seen
from client import MULLVAD_MARK, Krtek
from net import sh

QUESTION, TITLE = 5, "Local rules by interface and range"
ALLOWED = "192.168.1.16/29"  # holds the device .20, not the neighbor .30
WHOLE_LAN = "192.168.1.0/24"


def plan(ranges, iface="phys1"):
    krtek = Krtek()
    krtek.local = [(iface, prefix) for prefix in ranges]
    krtek.local_ranges = list(ranges)
    return krtek


def move_to(number):
    net.phys(3 - number, up=False)
    net.phys(number)
    time.sleep(1)


def marked_dns():
    """The forwarder's own query to this network's resolver, marked as it would be."""
    script = (
        "import socket,sys; s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.settimeout(2);"
        f"s.setsockopt(socket.SOL_SOCKET,36,{MULLVAD_MARK});"
        "s.sendto(bytes.fromhex('000101000001000000000000037777770474657374000001''0001'),('192.168.1.1',53));"
        "print(len(s.recv(512))>0)"
    )
    return sh(f'python3 -c "{script}"', check=False).endswith("True")


def on_own_network(report):
    krtek = plan([ALLOWED])
    krtek.up()
    allowed, neighbor = probe("tcp", net.LAN_DEVICE), probe("udp", net.LAN_NEIGHBOR)
    report.expect("the allowed device answers, its neighbor gets nothing",
                  allowed.get("node") == "pp-lan1" and not received("pp-lan1", neighbor["token"]),
                  allowed=allowed, neighbor=neighbor)
    krtek.down()
    krtek = plan([WHOLE_LAN])
    krtek.up()
    neighbor = probe("udp", net.LAN_NEIGHBOR)
    report.control("with the whole network allowed the neighbor is reached",
                   received("pp-lan1", neighbor["token"]), result=neighbor)
    krtek.down()


def on_other_network(report, state):
    """The same range on another network: its devices stay blocked, the network still has to work."""
    krtek = plan([WHOLE_LAN])
    krtek.resolver = net.LAN_GATEWAY
    krtek.up()
    since = time.time()
    device = probe("udp", net.LAN_DEVICE)
    report.expect(f"other network, Mullvad {state}: the rule's range is blocked",
                  not seen("pp-lan2", since, [f"{net.LAN_DEVICE}/32"]), result=device)
    web = probe("tcp", net.WEB4)
    report.expect(f"other network, Mullvad {state}: the gateway still carries traffic", web["ok"], result=web)
    if state == "disconnected":
        report.expect("other network: the forwarder's marked query reaches the network's DNS", marked_dns())
        gateway = probe("tcp", net.LAN_GATEWAY)
        report.note("other network: an app talking to the gateway itself, for example a login page",
                    reached=gateway["ok"])
        dns = sh(f"dig +time=1 +tries=1 +short www.test @{net.LAN_GATEWAY}", check=False)
        report.note("other network: an app asking the network's DNS directly", answered="192.0.2" in dns)
        krtek.firewall = False
        sh("nft delete table inet krtek")
        device = probe("udp", net.LAN_DEVICE)
        report.control("other network with blocking off", received("pp-lan2", device["token"]), result=device)
    krtek.down()


def home_range_on_this_network(report):
    """The cafe uses the home range itself: home wins, but the gateway must still work."""
    krtek = Krtek()
    krtek.ranges4 = [WHOLE_LAN, *net.HOME_RANGES4]
    krtek.up()
    since = time.time()
    device, web = probe("udp", net.LAN_DEVICE), probe("tcp", net.WEB4)
    report.expect("home range equals this network: its devices are not contacted locally, the web works",
                  not seen("pp-lan2", since, [f"{net.LAN_DEVICE}/32"]) and web["ok"], device=device, web=web)
    report.note("home range equals this network: marked DNS to the gateway without an exception",
                answered=marked_dns())
    krtek.resolver = net.LAN_GATEWAY
    krtek.refresh()
    report.note("the same with the resolver opened in Krtek's table only", answered=marked_dns())
    krtek.rule_skips_mark = True
    krtek.refresh()
    report.expect("home range equals this network: marked DNS works once the routing rule skips the mark too", marked_dns())
    krtek.down()


def run(report, mullvad):
    mullvad.connect()
    on_own_network(report)
    try:
        move_to(2)
        mullvad.wait("connected")
        on_other_network(report, "connected")
        mullvad.disconnect()
        on_other_network(report, "disconnected")
        home_range_on_this_network(report)
    finally:
        move_to(1)
        mullvad.disconnect()
