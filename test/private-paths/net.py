#!/usr/bin/env python3
"""The test network: `net.py up` builds it, `net.py down` removes it.

The client is the machine's own network namespace. Everything else is a
namespace named pp-*. See README.md for the picture.
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import time

import guard

HERE = pathlib.Path(__file__).resolve().parent
WORK = pathlib.Path(os.environ.get("PP_WORK", "/home/tester/work/private-paths"))
RESOLV_CONF = pathlib.Path("/etc/resolv.conf")
STATE, LOGS = WORK / "state", WORK / "logs"

# Namespace -> addresses that answer echo and DNS, and the A record its DNS returns.
WEB4, WEB6 = "192.0.2.80", "2001:db8:80::80"
PUBLIC_DNS, PUBLIC_DNS6 = "192.0.2.53", "2001:db8:80::53"
LAN_GATEWAY, LAN_DEVICE, LAN_NEIGHBOR = "192.168.1.1", "192.168.1.20", "192.168.1.30"
LAN_CLIENT = {"pp-lan1": "192.168.1.100", "pp-lan2": "192.168.1.200"}
LAN_GATEWAY6, LAN_DEVICE6, LAN_NEIGHBOR6 = "fd01:0:1::1", "fd01:0:1::20", "fd01:0:1::30"
LAN_CLIENT6 = {"pp-lan1": "fd01:0:1::100", "pp-lan2": "fd01:0:1::200"}
HOME_DEVICE4, HOME_DEVICE6 = "192.168.50.20", "fd50:0:50::20"
HOME_DNS, HOME_DNS6 = "192.168.50.53", "fd50:0:50::53"
# On the plain network and at home too. Private only once a plan names the range.
LATER4, LATER6 = "192.168.60.20", "fd50:0:60::20"
LATER_RANGES4, LATER_RANGES6 = ["192.168.60.0/24"], ["fd50:0:60::/64"]
MULLVAD_GW4, MULLVAD_GW6 = "10.64.0.1", "fc00:bbbb:bbbb:bb01::1"
LAN_HOSTS = [LAN_GATEWAY, LAN_DEVICE, LAN_NEIGHBOR, LAN_GATEWAY6, LAN_DEVICE6, LAN_NEIGHBOR6]
NODES = {
    "pp-inet": {"echo": [WEB4, WEB6, LATER4, LATER6], "dns": [PUBLIC_DNS, PUBLIC_DNS6], "answer": "192.0.2.101"},
    "pp-lan1": {"echo": LAN_HOSTS, "dns": [LAN_GATEWAY, LAN_GATEWAY6], "answer": "192.0.2.102"},
    "pp-lan2": {"echo": LAN_HOSTS, "dns": [LAN_GATEWAY, LAN_GATEWAY6], "answer": "192.0.2.103"},
    "pp-mullvad": {"echo": [MULLVAD_GW4, MULLVAD_GW6], "dns": [MULLVAD_GW4, MULLVAD_GW6], "answer": "192.0.2.104"},
    "pp-home": {"echo": [HOME_DEVICE4, HOME_DEVICE6, LATER4, LATER6], "dns": [HOME_DNS, HOME_DNS6], "answer": "192.0.2.105"},
}
# Watches what leaves on the management link, the one way out that no test server sees.
MANAGEMENT = "pp-management"

# Outer addresses of the two WireGuard servers, and the addresses they give the client.
MULLVAD_ENDPOINT, HOME_ENDPOINT = "198.51.100.10", "198.51.100.22"
HOME_ENDPOINT6 = "2001:db8:b::22"
WG_PORT = 51820
MULLVAD_CLIENT = ["10.100.0.2", "fc00:bbbb:bbbb:bb01::2"]
HOME_CLIENT = ["10.50.0.2", "fd50:0:1::2"]
HOME_RANGES4 = ["192.168.50.0/24", "10.50.0.0/24"]
HOME_RANGES6 = ["fd50:0:50::/64", "fd50:0:1::/64"]

# Mullvad's split tunnel connection mark: its firewall accepts what carries it in every state.
MULLVAD_EXCLUDED_CT_MARK = 0xF41

# What `down` recognizes in the routing rules, and the forwarder's addresses.
KRTEK_TABLES = (0x6B72,)
KRTEK_MARK_RULES = ("fwmark 0x6b73", "fwmark 0x6b75", "fwmark 0x6b76")
KRTEK_RULES = tuple(f"lookup {table}" for table in KRTEK_TABLES) + KRTEK_MARK_RULES
MULLVAD_RULES = ("0x6d6f6c65", "suppress_prefixlength 0")
FORWARDER4, FORWARDER6 = "127.0.10.53", "fd6b:7274:656b::53"


def sh(command, check=True, stdin=None):
    done = subprocess.run(command, shell=True, text=True, capture_output=True, input=stdin, check=False)
    if check and done.returncode:
        raise RuntimeError(f"{command}\n{done.stdout}{done.stderr}")
    return done.stdout.strip()


def ns(name, command, check=True):
    return sh(f"ip netns exec {name} {command}", check)


def key(name):
    """A WireGuard key pair, kept for the life of the work directory."""
    path = STATE / f"{name}.key"
    if not path.exists():
        path.write_text(sh("wg genkey") + "\n")
        path.chmod(0o600)
    private = path.read_text().strip()
    return private, sh("wg pubkey", stdin=private)


def link(name, near, near_addresses, far, far_addresses):
    """Connect namespace `name` to pp-inet."""
    sh(f"ip link add {near} netns {name} type veth peer name {far} netns pp-inet")
    for where, device, addresses in ((name, near, near_addresses), ("pp-inet", far, far_addresses)):
        for address in addresses:
            ns(where, f"ip addr add {address} dev {device} nodad")
        ns(where, f"ip link set {device} up")


def nat(name, outside):
    ns(name, "nft add table ip pp")
    ns(name, "nft 'add chain ip pp post { type nat hook postrouting priority 100; }'")
    ns(name, f"nft add rule ip pp post oifname {outside} masquerade")


def server(name, device, peer, addresses):
    """A WireGuard server that accepts any inner source, so a leak is visible after decryption."""
    private, _ = key(name)
    ns(name, f"ip link add {device} type wireguard")
    path = STATE / f"{name}.key"
    path.write_text(private + "\n")
    ns(name, f"wg set {device} listen-port {WG_PORT} private-key {path} peer {key(peer)[1]} allowed-ips 0.0.0.0/0,::/0")
    for address in addresses:
        ns(name, f"ip addr add {address} dev {device} nodad")
    ns(name, f"ip link set {device} up")


def home_server(alive):
    """A dead peer: packets still reach its machine, and nothing answers."""
    ns("pp-home", "nft delete table inet dead", check=False)
    if not alive:
        ns("pp-home", "nft add table inet dead")
        for hook, port in (("input", "dport"), ("output", "sport")):
            ns("pp-home", f"nft 'add chain inet dead {hook} {{ type filter hook {hook} priority 0; }}'")
            ns("pp-home", f"nft add rule inet dead {hook} udp {port} {WG_PORT} drop")


def lan(name, device, transit, gateway6, client6):
    """A physical LAN: gateway, DNS and two devices, all on 192.168.1.0/24."""
    sh(f"ip link add {device} type veth peer name lan0 netns {name}")
    for address in (LAN_GATEWAY, LAN_DEVICE, LAN_NEIGHBOR):
        ns(name, f"ip addr add {address}/24 dev lan0")
    for address in (LAN_GATEWAY6, LAN_DEVICE6, LAN_NEIGHBOR6):
        ns(name, f"ip addr add {address}/64 dev lan0 nodad")
    ns(name, f"ip addr add {gateway6}/64 dev lan0 nodad")
    ns(name, "ip link set lan0 up")
    near4, far4, near6, far6 = transit
    link(name, "wan0", [f"{near4}/30", f"{near6}/64"], f"to-{device}", [f"{far4}/30", f"{far6}/64"])
    ns(name, f"ip route add default via {far4}")
    ns(name, f"ip -6 route add default via {far6}")
    # The client uses its local address towards other local ranges, so answers need a way back too.
    for address in (client6, LAN_CLIENT6[name]):
        ns("pp-inet", f"ip -6 route add {address}/128 via {near6}")
    nat(name, "wan0")


def client_link(device, address, addresses6, gateway6, up=True):
    """Bring a physical link of the client up with its default route, or take it down."""
    if not up:
        sh(f"ip link set {device} down")
        return
    sh(f"ip link set {device} up")
    sh(f"ip addr replace {address}/24 dev {device}")
    for address6 in addresses6:
        sh(f"ip -6 addr replace {address6}/64 dev {device} nodad")
    sh(f"ip route replace default via {LAN_GATEWAY} dev {device} metric 50")
    sh(f"ip -6 route replace default via {gateway6} dev {device} metric 50")


def phys(number, up=True):
    addresses6 = [f"2001:db8:{number}::2", LAN_CLIENT6[f"pp-lan{number}"]]
    client_link(f"phys{number}", LAN_CLIENT[f"pp-lan{number}"], addresses6, f"2001:db8:{number}::1", up)


def boot():
    return pathlib.Path("/proc/sys/kernel/random/boot_id").read_text().strip()


PROFILE_SETTINGS = ("ipv4.never-default", "ipv6.never-default", "ipv4.ignore-auto-dns", "ipv6.ignore-auto-dns")


def exempt_management():
    """Keep the operator's SSH route working through every firewall and route change.

    Mullvad's own exclusion mark does it: its table accepts the mark in all
    states, and this table is never replaced. Nothing else may use the link: no
    default route, no DNS, no other host. `management_drops` tells whether
    anything tried, and the MANAGEMENT witness sees what still left.
    """
    path = STATE / "management.json"
    if path.exists():
        if json.loads(path.read_text())["boot"] == boot():
            return
        # Firewall and routes went with the reboot, the profile's settings did not.
        restore_management()
        time.sleep(2)
    default = json.loads(sh("ip -j route show default"))[0]
    device = default["dev"]
    peers = set()
    listing = sh("ss -Hnt state established '( sport = :22 )'")
    for line in listing.splitlines():
        peers.add(re.sub(r"^\[?(?:::ffff:)?([^\]]*)\]?:\d+$", r"\1", line.split()[3]))
    subnet = next(route["dst"] for route in json.loads(sh(f"ip -j route show dev {device} proto kernel")) if "/" in route["dst"])
    connection = sh(f"nmcli -g GENERAL.CONNECTION device show {device}", check=False)
    profile = {name: sh(f"nmcli -g {name} connection show '{connection}'") for name in PROFILE_SETTINGS} if connection else {}
    path.write_text(json.dumps(
        {"boot": boot(), "default": default, "peers": sorted(peers), "connection": connection, "profile": profile}))
    if connection:
        # Otherwise NetworkManager brings the default route and the resolver back when it restarts.
        sh(f"nmcli connection modify '{connection}' {' '.join(f'{name} yes' for name in PROFILE_SETTINGS)}")
        sh(f"nmcli device reapply {device}")
    for peer in peers:
        if peer and ":" not in peer:
            sh(f"ip route replace {peer}/32 via {default['gateway']} dev {device}", check=False)
    sh(
        "nft -f -",
        stdin=f"""
        table inet pp_management {{
          counter dns {{ }}
          counter multicast_names {{ }}
          counter multicast {{ }}
          counter elsewhere {{ }}
          chain incoming {{
            type filter hook prerouting priority mangle; policy accept;
            iifname "{device}" ct mark set {MULLVAD_EXCLUDED_CT_MARK}
          }}
          chain outgoing {{
            type filter hook output priority mangle - 1; policy accept;
            oifname "{device}" ct mark set {MULLVAD_EXCLUDED_CT_MARK}
          }}
          chain leaving {{
            type filter hook postrouting priority 300; policy accept;
            oifname != "{device}" accept
            meta l4proto {{ tcp, udp }} th dport {{ 53, 853 }} counter name dns drop
            meta l4proto {{ tcp, udp }} th dport {{ 5353, 5355 }} counter name multicast_names drop
            udp dport 67 accept comment "address renewal"
            ip daddr 224.0.0.0/4 counter name multicast drop
            ip daddr != {subnet} log prefix "pp-elsewhere " flags skuid counter name elsewhere drop
            ip6 daddr != {{ fe80::/10, ff00::/8 }} log prefix "pp-elsewhere " flags skuid counter name elsewhere drop
          }}
        }}""",
    )
    sh("ip route flush default")
    sh("ip -6 route flush default", check=False)
    sh(f"sysctl -qw net.ipv6.conf.{device}.accept_ra=0")


def management_drops():
    """Packets that tried to leave on the management link and were stopped there."""
    counters = json.loads(sh("nft -j list counters table inet pp_management"))["nftables"]
    return {entry["counter"]["name"]: entry["counter"]["packets"] for entry in counters if "counter" in entry}


def restore_management():
    path = STATE / "management.json"
    if not path.exists():
        return
    saved = json.loads(path.read_text())
    default = saved["default"]
    if saved["connection"]:
        settings = " ".join(f"{name} {value}" for name, value in saved["profile"].items())
        sh(f"nmcli connection modify '{saved['connection']}' {settings}", check=False)
        sh(f"nmcli device reapply {default['dev']}", check=False)
    if not sh("ip route show default"):
        sh(f"ip route add default via {default['gateway']} dev {default['dev']} metric {default.get('metric', 100)}", check=False)
    for peer in saved["peers"]:
        sh(f"ip route del {peer}/32", check=False)
    sh("nft delete table inet pp_management", check=False)
    path.unlink()


RESOLVED = "systemd-resolved.service systemd-resolved-varlink.socket systemd-resolved-monitor.socket"


def stop_resolved():
    """Its sockets start it again at the next lookup, so stopping the service is not enough."""
    sh(f"systemctl mask --runtime --now {RESOLVED}", check=False)


def use_resolved():
    """systemd-resolved is what Mullvad prefers when it runs. Q6 tests the other managers."""
    saved = STATE / "resolv.conf.machine"
    if not saved.exists() and not RESOLV_CONF.is_symlink():
        saved.write_text(RESOLV_CONF.read_text())
    RESOLV_CONF.unlink(missing_ok=True)
    RESOLV_CONF.symlink_to("/run/systemd/resolve/stub-resolv.conf")
    sh(f"systemctl unmask --runtime {RESOLVED}", check=False)
    sh("systemctl start systemd-resolved")
    sh(f"resolvectl dns phys1 {LAN_GATEWAY}")
    sh("resolvectl default-route phys1 yes")


def restore_machine_dns():
    saved = STATE / "resolv.conf.machine"
    if saved.exists():
        stop_resolved()
        sh(f"systemctl unmask --runtime {RESOLVED}", check=False)
        RESOLV_CONF.unlink(missing_ok=True)
        RESOLV_CONF.write_text(saved.read_text())
        saved.unlink()


def up():
    guard.require()
    for path in (STATE, LOGS):
        path.mkdir(parents=True, exist_ok=True)
    # From here on `down` may delete what carries Mullvad's names.
    (STATE / "running").write_text(boot())
    exempt_management()
    subprocess.run(["modprobe", "-a", "wireguard", "dummy", "veth"], check=True)
    # Fixed addresses belong to the scripts, not to whatever manages the machine's links.
    if sh("systemctl is-active NetworkManager", check=False) == "active":
        for number in (1, 2):
            sh(f"nmcli device set phys{number} managed no", check=False)
    for name in NODES:
        sh(f"ip netns add {name}")
        ns(name, "ip link set lo up")
        ns(name, "sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1 net.ipv4.conf.all.rp_filter=0")
    ns("pp-inet", "ip link add public type dummy")
    for address in (f"{WEB4}/32", f"{PUBLIC_DNS}/32", f"{WEB6}/128", f"{PUBLIC_DNS6}/128", f"{LATER4}/32", f"{LATER6}/128"):
        ns("pp-inet", f"ip addr add {address} dev public")
    ns("pp-inet", "ip link set public up")

    lan("pp-lan1", "phys1", ("203.0.113.2", "203.0.113.1", "2001:db8:f1::2", "2001:db8:f1::1"), "2001:db8:1::1", "2001:db8:1::2")
    lan("pp-lan2", "phys2", ("203.0.113.6", "203.0.113.5", "2001:db8:f2::2", "2001:db8:f2::1"), "2001:db8:2::1", "2001:db8:2::2")

    link("pp-mullvad", "wan0", [f"{MULLVAD_ENDPOINT}/30", "2001:db8:a::10/64"], "to-mullvad", ["198.51.100.9/30", "2001:db8:a::1/64"])
    link("pp-home", "wan0", [f"{HOME_ENDPOINT}/30", "2001:db8:b::22/64"], "to-home", ["198.51.100.21/30", "2001:db8:b::1/64"])
    for name, gateway, gateway6 in (("pp-mullvad", "198.51.100.9", "2001:db8:a::1"), ("pp-home", "198.51.100.21", "2001:db8:b::1")):
        ns(name, f"ip route add default via {gateway}")
        ns(name, f"ip -6 route add default via {gateway6}")

    server("pp-mullvad", "relay", "client-mullvad", [f"{MULLVAD_GW4}/32", f"{MULLVAD_GW6}/64"])
    ns("pp-mullvad", f"ip route add {MULLVAD_CLIENT[0]}/32 dev relay")
    nat("pp-mullvad", "wan0")
    ns("pp-mullvad", "nft add table ip6 pp")
    ns("pp-mullvad", "nft 'add chain ip6 pp post { type nat hook postrouting priority 100; }'")
    ns("pp-mullvad", "nft add rule ip6 pp post oifname wan0 masquerade")

    server("pp-home", "homewg", "client-home", ["10.50.0.1/24", "fd50:0:1::1/64"])
    # The server's own replies must not wander off when its tunnel is down and look like leaks.
    ns("pp-home", "ip route add unreachable 10.50.0.0/24 metric 9999")
    ns("pp-home", "ip -6 route add unreachable fd50:0:1::/64 metric 9999")
    ns("pp-home", "ip link add homelan type dummy")
    for address in (f"{HOME_DEVICE4}/24", f"{HOME_DNS}/24", f"{HOME_DEVICE6}/64", f"{HOME_DNS6}/64", f"{LATER4}/32", f"{LATER6}/128"):
        ns("pp-home", f"ip addr add {address} dev homelan nodad")
    ns("pp-home", "ip link set homelan up")

    for name, node in NODES.items():
        flags = [f"--echo {address}" for address in node["echo"]] + [f"--dns {address}" for address in node["dns"]]
        sh(
            f"systemd-run --quiet --collect --unit={name} -p NetworkNamespacePath=/run/netns/{name}"
            f" python3 {HERE}/node.py {name} {LOGS}/{name}.jsonl --answer {node['answer']} {' '.join(flags)}"
        )
    device = json.loads((STATE / "management.json").read_text())["default"]["dev"]
    sh(f"systemd-run --quiet --collect --unit={MANAGEMENT} python3 {HERE}/node.py {MANAGEMENT} {LOGS}/{MANAGEMENT}.jsonl --leaving {device}")
    phys(1)
    use_resolved()
    time.sleep(1)


def remove_leftovers():
    """Everything any question sets up, so that an interrupted run leaves nothing either."""
    sh("pkill -KILL -x native-paths", check=False)
    files = list(pathlib.Path("/etc/NetworkManager/conf.d").glob("*-private-paths*.conf"))
    for path in files:
        path.unlink()
    for line in sh("nmcli -t -f UUID,NAME connection", check=False).splitlines():
        uuid, name = line.split(":", 1)
        if name.startswith("pp-") or name in ("krtek-dns", "mullvad-dns"):
            sh(f"nmcli connection delete uuid {uuid}", check=False)
    for table in ("inet krtek-private", "netdev krtek", "inet krtek"):
        sh(f"nft delete table {table}", check=False)
    for family in ("-4", "-6"):
        for line in sh(f"ip {family} rule show", check=False).splitlines():
            if any(word in line for word in KRTEK_RULES + MULLVAD_RULES):
                sh(f"ip {family} rule del priority {line.split(':')[0]}", check=False)
        for table in KRTEK_TABLES:
            sh(f"ip {family} route flush table {table}", check=False)
    for device in ("phys1", "phys2", "krtek-wg", "wg0-mullvad", "krtek-dns", "pp-first"):
        sh(f"ip link del {device}", check=False)
    sh(f"ip -6 addr del {FORWARDER6}/128 dev lo", check=False)
    sh("rm -rf /sys/fs/bpf/pp")
    for entry in ("lo.krtek", "phys1"):
        sh(f"resolvconf -d {entry}", check=False)
    for name in sh("ip netns list", check=False).split("\n"):
        if name.startswith("pp-"):
            sh(f"ip netns del {name.split()[0]}", check=False)
    if pathlib.Path("/sys/module/mac80211_hwsim").exists():
        sh("systemctl stop NetworkManager iwd wpa_supplicant", check=False)
        time.sleep(1)
        sh("modprobe -r mac80211_hwsim", check=False)
        sh("systemctl start NetworkManager", check=False)
    return bool(files)


def down():
    guard.require()
    sh("systemctl stop 'pp-*.service'", check=False)
    sh("systemctl reset-failed 'pp-*'", check=False)
    restart = remove_leftovers()
    had_changed_dns = (STATE / "resolv.conf.machine").exists()
    restore_machine_dns()
    restore_management()
    if had_changed_dns or restart:
        # It decides how to write resolv.conf when it starts.
        sh("systemctl restart NetworkManager", check=False)
    (STATE / "running").unlink(missing_ok=True)


if __name__ == "__main__":
    {"up": up, "down": down}[sys.argv[1]]()
