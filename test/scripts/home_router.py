"""Linux substrate for the device guest's disposable Home WireGuard peer.

Call from the pinned device runner after verifying its owned TAP. The WireGuard
interface is born in the underlay namespace, then moved into the router
namespace: the kernel retains the UDP socket in the birth namespace, while
decrypted packets enter a separate routing table. This code never changes the
guest's default routes, forwarding settings or existing firewall rules.
"""

import argparse
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import subprocess
import time
import uuid


ENDPOINTS = ("10.77.10.60", "10.77.10.61")
CLIENT_ADDRESSES = ("10.77.12.2/32", "fd71:7274:656b:12::2/128")
LAN_PREFIXES = ("10.77.13.0/24", "fd71:7274:656b:13::/64")
LAN_GATEWAYS = ("10.77.13.1/24", "fd71:7274:656b:13::1/64")
TARGET_ADDRESSES = ("10.77.13.2/24", "fd71:7274:656b:13::2/64")
PORT = 51872
# Linux disables IPv6 on an interface below IPv6's minimum link MTU.
MTU = 1280
# Phase 2a imports this smaller client MTU so the Android TUN can transmit
# a packet above the Home target limit without changing either kernel link.
MATRIX_HOME_MTU = 1200


def run(*argv, namespace=None, data=None, expected_exit=0):
    prefix = ["sudo", "-n"]
    if namespace is not None:
        prefix += ["ip", "netns", "exec", namespace]
    result = subprocess.run(
        [*prefix, *map(str, argv)], input=data, capture_output=True, timeout=15
    )
    if result.returncode != expected_exit:
        # Some callers supply key material to wg on stdin. Do not retain stderr
        # or propagate any command arguments as part of the exception.
        label = " ".join(map(str, argv[:2]))
        raise RuntimeError(f"{label}: expected exit {expected_exit}, got {result.returncode}")
    return result.stdout


def link(interface, namespace=None):
    return json.loads(run("ip", "-j", "link", "show", "dev", interface,
                          namespace=namespace))[0]


def delete_link(interface, index, namespace=None):
    if link(interface, namespace)["ifindex"] != index:
        raise RuntimeError("Refusing to delete a changed link")
    run("ip", "link", "del", "dev", interface, namespace=namespace)


@contextmanager
def network_namespace():
    name = f"kh{uuid.uuid4().hex[:12]}"
    path = Path("/run/netns") / name
    run("ip", "netns", "add", name)
    identity = namespace_identity(path)
    try:
        yield name
    finally:
        if namespace_identity(path) != identity or run("ip", "netns", "pids", name).strip():
            raise RuntimeError("Refusing to remove a changed or busy Home namespace")
        run("ip", "netns", "del", name)
        run("test", "!", "-e", path)


def namespace_identity(path):
    # ip netns storage can be searchable only by root (including when sudo
    # inherits a private umask). Observe it with the same authority as ip.
    return run("stat", "-Lc", "%d:%i", path).strip()


def make_wg_interface(name, birth_namespace, live_namespace, owners):
    run("ip", "link", "add", "dev", name, "type", "wireguard",
        namespace=birth_namespace)
    location = birth_namespace
    index = link(name, location)["ifindex"]

    def cleanup():
        delete_link(name, index, location)

    owners.callback(cleanup)
    if birth_namespace != live_namespace:
        run("ip", "link", "set", "dev", name, "netns", live_namespace,
            namespace=birth_namespace)
        location = live_namespace
        index = link(name, location)["ifindex"]


def generate_key(path):
    private = run("wg", "genkey")
    with create_private_file(path) as handle:
        handle.write(private)
    return run("wg", "pubkey", data=private).decode().strip()


def create_private_file(path):
    return open(path, "xb", opener=lambda name, flags: os.open(name, flags, 0o600))


def add_underlay_address(interface, namespace, address, index, owners):
    run("ip", "addr", "add", address, "dev", interface, namespace=namespace)

    def cleanup():
        if link(interface, namespace)["ifindex"] != index:
            raise RuntimeError("Refusing to modify a changed Home underlay")
        run("ip", "addr", "del", address, "dev", interface, namespace=namespace)

    owners.callback(cleanup)


def make_veth(first, first_ns, second, second_ns):
    # Both links are created directly in namespaces owned by the fixture.
    run("ip", "link", "add", first, "type", "veth", "peer", "name", second,
        "netns", second_ns, namespace=first_ns)
    for interface, namespace in ((first, first_ns), (second, second_ns)):
        run("ip", "link", "set", "dev", interface, "up", namespace=namespace)


def configure_lan(router, lan):
    make_veth("lan", router, "host", lan)
    run("sysctl", "-qw", "net.ipv4.ip_forward=1", "net.ipv6.conf.all.forwarding=1",
        namespace=router)
    for gateway, target, client in zip(LAN_GATEWAYS, TARGET_ADDRESSES, CLIENT_ADDRESSES):
        add_address(gateway, "lan", router)
        add_address(target, "host", lan)
        run("ip", "route", "add", client, "via", gateway.split("/")[0], "dev", "host",
            namespace=lan)


def add_address(address, interface, namespace):
    options = ["nodad"] if ":" in address else []
    run("ip", "addr", "add", address, "dev", interface, *options, namespace=namespace)


@dataclass(frozen=True)
class HomeRouter:
    namespace: str
    interface: str
    lan_namespace: str
    client_public: str
    router_public: str

    def latest_handshake(self):
        # No private key, configuration dump or credential-bearing output.
        row = run("wg", "show", self.interface, "latest-handshakes",
                  namespace=self.namespace).split()
        if len(row) != 2:
            raise RuntimeError("Expected one Home peer")
        return int(row[1])

    def stop_peer(self):
        run("wg", "set", self.interface, "peer", self.client_public, "remove",
            namespace=self.namespace)

    def start_peer(self):
        run("wg", "set", self.interface, "peer", self.client_public,
            "allowed-ips", ",".join(CLIENT_ADDRESSES), namespace=self.namespace)


@contextmanager
def home_router(underlay, ifindex, private_dir, underlay_namespace):
    """Own the router and endpoint aliases in an isolated guest underlay.

    The caller must own and validate the underlay namespace. WireGuard listens
    on a wildcard socket in that namespace; never pass the guest's default
    namespace. Keep private_dir outside evidence collection.
    """
    if not underlay_namespace:
        raise ValueError("Home requires an isolated underlay namespace")
    if not re.fullmatch(r"[a-zA-Z0-9_-]{1,15}", underlay):
        raise ValueError("Invalid Home underlay name")
    if link(underlay, underlay_namespace)["ifindex"] != ifindex:
        raise RuntimeError("Wrong Home underlay identity")
    client_key = private_dir / "client.key"
    router_key = private_dir / "router.key"
    with ExitStack() as owners:
        private_dir.mkdir(mode=0o700)
        owners.callback(private_dir.rmdir)
        owners.callback(client_key.unlink, missing_ok=True)
        owners.callback(router_key.unlink, missing_ok=True)
        client_public = generate_key(client_key)
        router_public = generate_key(router_key)
        profile = private_dir / "home.conf"
        owners.callback(profile.unlink, missing_ok=True)
        # Initially numeric for fixture calibration. The campaign's isolated
        # DNS control must replace the endpoint with its test-only hostname.
        with create_private_file(profile) as handle:
            handle.write(b"[Interface]\nPrivateKey = " + client_key.read_bytes())
            handle.write((f"Address = {', '.join(CLIENT_ADDRESSES)}\nMTU = {MTU}\n"
                          f"[Peer]\nPublicKey = {router_public}\n"
                          f"Endpoint = {ENDPOINTS[0]}:{PORT}\n"
                          f"AllowedIPs = {', '.join(LAN_PREFIXES)}\n").encode())

        for address in ENDPOINTS:
            add_underlay_address(underlay, underlay_namespace,
                                 f"{address}/32", ifindex, owners)
        router = owners.enter_context(network_namespace())
        lan = owners.enter_context(network_namespace())
        configure_lan(router, lan)
        wg = f"kw{uuid.uuid4().hex[:10]}"
        make_wg_interface(wg, underlay_namespace, router, owners)
        run("wg", "set", wg, "listen-port", PORT, "private-key", "/dev/stdin",
            data=router_key.read_bytes(), namespace=router)
        peer = HomeRouter(router, wg, lan, client_public, router_public)
        peer.start_peer()
        run("ip", "link", "set", wg, "mtu", 1420, "up", namespace=router)
        for address in CLIENT_ADDRESSES:
            run("ip", "route", "add", address, "dev", wg, namespace=router)
        yield peer


def configure_client(client_underlay, client, private_dir, owners):
    interface = "home"
    make_wg_interface(interface, client_underlay, client, owners)
    profile = (private_dir / "home.conf").read_bytes().splitlines(keepends=True)
    # Apply the fixture's exported wg-quick profile, not a second copy of the
    # peer settings. wg setconf consumes only the WireGuard-specific fields.
    settings = b"".join(row for row in profile if not row.startswith((b"Address", b"MTU")))
    run("wg", "setconf", interface, "/dev/stdin", data=settings, namespace=client)
    for address in CLIENT_ADDRESSES:
        add_address(address, interface, client)
    run("ip", "link", "set", "dev", interface, "mtu", MTU, "up", namespace=client)
    for prefix in LAN_PREFIXES:
        run("ip", "route", "add", prefix, "dev", interface, namespace=client)
    return interface


def probe_lan(client, interface, *, reachable):
    for target in TARGET_ADDRESSES:
        run("ping", "-n", "-I", interface, "-c", 1, "-W", 3, target.split("/")[0],
            namespace=client, expected_exit=0 if reachable else 1)


def underlay_state(namespace):
    return (
        run("ip", "-j", "addr", "show", namespace=namespace),
        run("ip", "-4", "-j", "route", "show", "table", "all", namespace=namespace),
        run("ip", "-6", "-j", "route", "show", "table", "all", namespace=namespace),
    )


def ready_underlay_state(namespace, interface):
    # The self-test's veth acquires a kernel link-local address asynchronously.
    # Wait through duplicate address detection and local route creation before
    # saving the baseline; both rollback checks still compare the full state.
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        state = underlay_state(namespace)
        link_local = {
            address["local"]
            for link_state in json.loads(state[0])
            if link_state["ifname"] == interface
            for address in link_state["addr_info"]
            if address.get("protocol") == "kernel_ll"
            and not address.get("tentative") and not address.get("dadfailed")
        }
        if any(
            route.get("dev") == interface and route.get("dst") in link_local
            and route.get("table") == "local" and route.get("type") == "local"
            and route.get("protocol") == "kernel"
            for route in json.loads(state[2])
        ):
            return state
        time.sleep(0.05)
    raise RuntimeError("Home self-test underlay did not acquire a ready IPv6 link-local route")


class RollbackProbe(Exception):
    pass


def home_selftest(work_dir):
    """Run entirely in disposable guest namespaces; no emulator or TAP needed."""
    initial_namespaces = sorted(run("ip", "netns", "list").splitlines())
    private_dir = work_dir / f"home-selftest-{uuid.uuid4().hex}"
    with ExitStack() as owners:
        server_underlay = owners.enter_context(network_namespace())
        client_underlay = owners.enter_context(network_namespace())
        client = owners.enter_context(network_namespace())
        make_veth("underlay", server_underlay, "underlay", client_underlay)
        add_address("10.77.10.59/24", "underlay", server_underlay)
        add_address("10.77.10.58/24", "underlay", client_underlay)
        index = link("underlay", server_underlay)["ifindex"]
        baseline = ready_underlay_state(server_underlay, "underlay")

        with home_router("underlay", index, private_dir, server_underlay) as peer:
            files = sorted(path.name for path in private_dir.iterdir())
            if (files != ["client.key", "home.conf", "router.key"] or
                    private_dir.stat().st_mode & 0o777 != 0o700 or
                    any((private_dir / name).stat().st_mode & 0o777 != 0o600 for name in files)):
                raise RuntimeError("Home fixture key/profile permissions are not private")
            with ExitStack() as client_owners:
                interface = configure_client(client_underlay, client, private_dir, client_owners)
                if peer.latest_handshake() != 0:
                    raise RuntimeError("Expected no pre-existing handshake")
                probe_lan(client, interface, reachable=True)
                if not peer.latest_handshake():
                    raise RuntimeError("No router handshake after dual-stack LAN probes")
                peer.stop_peer()
                probe_lan(client, interface, reachable=False)
                # Start with empty sessions on both sides, so recovery cannot
                # pass using a previously established session.
                run("wg", "set", interface, "peer", peer.router_public, "remove", namespace=client)
                peer.start_peer()
                if peer.latest_handshake() != 0:
                    raise RuntimeError("Restarted peer retained a handshake")
                run("wg", "set", interface, "peer", peer.router_public,
                    "allowed-ips", ",".join(LAN_PREFIXES), "endpoint", f"{ENDPOINTS[1]}:{PORT}",
                    namespace=client)
                probe_lan(client, interface, reachable=True)
                if not peer.latest_handshake():
                    raise RuntimeError("No fresh handshake after restart at second endpoint")
        if underlay_state(server_underlay) != baseline or private_dir.exists():
            raise RuntimeError("Home fixture left underlay state or private files after success")
        try:
            with home_router("underlay", index, private_dir, server_underlay):
                raise RollbackProbe
        except RollbackProbe:
            pass
        if underlay_state(server_underlay) != baseline or private_dir.exists():
            raise RuntimeError("Home fixture left underlay state or private files after failure")
    if sorted(run("ip", "netns", "list").splitlines()) != initial_namespaces:
        raise RuntimeError("Home fixture left namespaces behind")
    return {
        "status": "PASS",
        "families": [4, 6],
        "routed_lan": True,
        "peer_stopped_unreachable": True,
        "fresh_handshake_after_restart": True,
        "second_numeric_endpoint": True,
        "rollback_success_and_failure": True,
        "android_exercised": False,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=home_selftest.__doc__)
    parser.add_argument("action", choices=["selftest"])
    parser.add_argument("--work-dir", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(home_selftest(args.work_dir), sort_keys=True))
