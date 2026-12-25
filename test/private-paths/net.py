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

HERE = pathlib.Path(__file__).resolve().parent
WORK = pathlib.Path(os.environ.get("PP_WORK", "/home/tester/work/private-paths"))
RESOLV_CONF = pathlib.Path("/etc/resolv.conf")
STATE, LOGS = WORK / "state", WORK / "logs"

# Namespace -> addresses that answer echo and DNS, and the A record its DNS returns.
WEB4, WEB6 = "192.0.2.80", "2001:db8:80::80"
PUBLIC_DNS = "192.0.2.53"
LAN_GATEWAY, LAN_DEVICE, LAN_NEIGHBOR = "192.168.1.1", "192.168.1.20", "192.168.1.30"
LAN_CLIENT = {"pp-lan1": "192.168.1.100", "pp-lan2": "192.168.1.200"}
HOME_DEVICE4, HOME_DEVICE6 = "192.168.50.20", "fd50:0:50::20"
HOME_DNS = "192.168.50.53"
MULLVAD_GW4, MULLVAD_GW6 = "10.64.0.1", "fc00:bbbb:bbbb:bb01::1"
NODES = {
    "pp-inet": {"echo": [WEB4, WEB6], "dns": [PUBLIC_DNS], "answer": "192.0.2.101"},
    "pp-lan1": {"echo": [LAN_GATEWAY, LAN_DEVICE, LAN_NEIGHBOR], "dns": [LAN_GATEWAY], "answer": "192.0.2.102"},
    "pp-lan2": {"echo": [LAN_GATEWAY, LAN_DEVICE, LAN_NEIGHBOR], "dns": [LAN_GATEWAY], "answer": "192.0.2.103"},
    "pp-mullvad": {"echo": [MULLVAD_GW4, MULLVAD_GW6], "dns": [MULLVAD_GW4], "answer": "192.0.2.104"},
    "pp-home": {"echo": [HOME_DEVICE4, HOME_DEVICE6], "dns": [HOME_DNS], "answer": "192.0.2.105"},
}

# Outer addresses of the two WireGuard servers, and the addresses they give the client.
MULLVAD_ENDPOINT, HOME_ENDPOINT = "198.51.100.10", "198.51.100.22"
WG_PORT = 51820
MULLVAD_CLIENT = ["10.100.0.2", "fc00:bbbb:bbbb:bb01::2"]
HOME_CLIENT = ["10.50.0.2", "fd50:0:1::2"]
HOME_RANGES4 = ["192.168.50.0/24", "10.50.0.0/24"]
HOME_RANGES6 = ["fd50:0:50::/64", "fd50:0:1::/64"]

# Mullvad's split tunnel connection mark: its firewall accepts what carries it in every state.
MULLVAD_EXCLUDED_CT_MARK = 0xF41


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
    ns(name, f"ip addr add {gateway6}/64 dev lan0 nodad")
    ns(name, "ip link set lan0 up")
    near4, far4, near6, far6 = transit
    link(name, "wan0", [f"{near4}/30", f"{near6}/64"], f"to-{device}", [f"{far4}/30", f"{far6}/64"])
    ns(name, f"ip route add default via {far4}")
    ns(name, f"ip -6 route add default via {far6}")
    ns("pp-inet", f"ip -6 route add {client6}/128 via {near6}")
    nat(name, "wan0")


def client_link(device, address, address6, gateway6, up=True):
    """Bring a physical link of the client up with its default route, or take it down."""
    if not up:
        sh(f"ip link set {device} down")
        return
    sh(f"ip link set {device} up")
    sh(f"ip addr replace {address}/24 dev {device}")
    sh(f"ip -6 addr replace {address6}/64 dev {device} nodad")
    sh(f"ip route replace default via {LAN_GATEWAY} dev {device} metric 50")
    sh(f"ip -6 route replace default via {gateway6} dev {device} metric 50")


def phys(number, up=True):
    client_link(f"phys{number}", LAN_CLIENT[f"pp-lan{number}"], f"2001:db8:{number}::2", f"2001:db8:{number}::1", up)


def exempt_management():
    """Keep the operator's SSH route working through every firewall and route change.

    Mullvad's own exclusion mark does it: its table accepts the mark in all
    states, and this table is never replaced. The default route is removed so
    nothing in the tests can reach the real internet or real Mullvad servers.
    """
    if (STATE / "management.json").exists():
        return
    default = json.loads(sh("ip -j route show default"))[0]
    device = default["dev"]
    peers = set()
    listing = sh("ss -Hnt state established '( sport = :22 )'")
    for line in listing.splitlines():
        peers.add(re.sub(r"^\[?(?:::ffff:)?([^\]]*)\]?:\d+$", r"\1", line.split()[3]))
    subnet = next(route["dst"] for route in json.loads(sh(f"ip -j route show dev {device} proto kernel")) if "/" in route["dst"])
    connection = sh(f"nmcli -g GENERAL.CONNECTION device show {device}", check=False)
    if connection:
        # Otherwise NetworkManager brings the default route back when it restarts.
        sh(f"nmcli connection modify '{connection}' ipv4.never-default yes ipv6.never-default yes")
        sh(f"nmcli device reapply {device}")
    for peer in peers:
        if peer and ":" not in peer:
            sh(f"ip route replace {peer}/32 via {default['gateway']} dev {device}", check=False)
    (STATE / "management.json").write_text(
        json.dumps({"default": default, "peers": sorted(peers), "connection": connection})
    )
    sh(
        "nft -f -",
        stdin=f"""
        table inet pp_management {{
          chain incoming {{
            type filter hook prerouting priority mangle; policy accept;
            iifname "{device}" ct mark set {MULLVAD_EXCLUDED_CT_MARK}
          }}
          chain outgoing {{
            type filter hook output priority mangle - 1; policy accept;
            oifname "{device}" ip daddr != {subnet} counter drop comment "never the real internet"
            oifname "{device}" ip6 daddr != {{ fe80::/10, ff00::/8 }} counter drop
            oifname "{device}" ct mark set {MULLVAD_EXCLUDED_CT_MARK}
          }}
        }}""",
    )
    sh("ip route flush default")
    sh("ip -6 route flush default", check=False)
    sh(f"sysctl -qw net.ipv6.conf.{device}.accept_ra=0")


def restore_management():
    path = STATE / "management.json"
    if not path.exists():
        return
    saved = json.loads(path.read_text())
    default = saved["default"]
    if saved["connection"]:
        sh(f"nmcli connection modify '{saved['connection']}' ipv4.never-default no ipv6.never-default no", check=False)
        sh(f"nmcli device reapply {default['dev']}", check=False)
    if not sh("ip route show default"):
        sh(f"ip route add default via {default['gateway']} dev {default['dev']} metric {default.get('metric', 100)}")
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
    for path in (STATE, LOGS):
        path.mkdir(parents=True, exist_ok=True)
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
    for address in (f"{WEB4}/32", f"{PUBLIC_DNS}/32", f"{WEB6}/128"):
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
    for address in (f"{HOME_DEVICE4}/24", f"{HOME_DNS}/24", f"{HOME_DEVICE6}/64"):
        ns("pp-home", f"ip addr add {address} dev homelan nodad")
    ns("pp-home", "ip link set homelan up")

    for name, node in NODES.items():
        flags = [f"--echo {address}" for address in node["echo"]] + [f"--dns {address}" for address in node["dns"]]
        sh(
            f"systemd-run --quiet --collect --unit={name} -p NetworkNamespacePath=/run/netns/{name}"
            f" python3 {HERE}/node.py {name} {LOGS}/{name}.jsonl --answer {node['answer']} {' '.join(flags)}"
        )
    phys(1)
    use_resolved()
    time.sleep(1)


def down():
    sh("systemctl stop 'pp-*.service'", check=False)
    for table in ("krtek", "mullvad"):
        sh(f"nft delete table inet {table}", check=False)
    sh("nmcli connection delete mullvad-dns", check=False)
    for device in ("phys1", "phys2", "home0", "wg0-mullvad"):
        sh(f"ip link del {device}", check=False)
    for name in NODES:
        sh(f"ip netns del {name}", check=False)
    had_changed_dns = (STATE / "resolv.conf.machine").exists()
    restore_machine_dns()
    restore_management()
    if had_changed_dns:
        # It decides how to write resolv.conf when it starts.
        sh("systemctl restart NetworkManager", check=False)


if __name__ == "__main__":
    {"up": up, "down": down}[sys.argv[1]]()
