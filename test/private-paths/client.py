"""The client side: Mullvad's daemon, and Krtek's native Linux adapter.

`Krtek` does with `ip`, `nft` and one GotaTun process what the adapter would do
over netlink. Each protection can be switched off, so a check can prove that it
would notice the leak.

With PP_SYSTEM=native the crate `krtek-native-paths` sets routes, rules and
firewall instead (see `native.py`), for every plan it can carry out. To switch a
protection off, the crate is killed and then loses exactly that part.
"""

import json
import os
import pathlib
import threading
import time

import net
import native
from net import sh

HERE = pathlib.Path(__file__).resolve().parent
BIN = pathlib.Path(os.environ.get("PP_BIN", "/home/tester/work/bin"))

MULLVAD_MARK = 0x6D6F6C65
MULLVAD_TABLE = 0x6D6F6C65
EXCLUDED_CGROUP = 0x4D9F41  # net_cls class of mullvad-exclude; a cgroup2 build matches the path instead
DNS = "meta l4proto { tcp, udp } th dport 53"
MULLVAD_IFACE = "wg0-mullvad"
KRTEK_TABLE = 0x6B72
# Set on the nested tunnel's socket. Not Mullvad's mark, so routing sends it into Mullvad.
NESTED_MARK = 0x6B73
# Only the DNS forwarder's sockets carry these. One follows the routing rules into a tunnel,
# the other goes to the plain network. Mullvad's mark would not do: excluded apps carry it too.
DNS_TUNNEL_MARK, DNS_DIRECT_MARK = 0x6B74, 0x6B75
DNS_MARKS = f"{{ {DNS_TUNNEL_MARK}, {DNS_DIRECT_MARK} }}"
HOME_IFACE = "krtek-wg"
WITHDRAW_LOCAL = "nft flush chain inet krtek-private local"


class Mullvad:
    """The real daemon, connected to the stand-in server through its custom relay setting."""

    env = {
        "MULLVAD_SETTINGS_DIR": net.WORK / "daemon/settings",
        "MULLVAD_CACHE_DIR": net.WORK / "daemon/cache",
        "MULLVAD_LOG_DIR": net.WORK / "daemon/log",
        "MULLVAD_RESOURCE_DIR": net.WORK / "daemon/resources",
        "MULLVAD_RPC_SOCKET_PATH": net.WORK / "daemon/rpc.sock",
    }

    def __init__(self, binary="mullvad-daemon", extra_env=None):
        self.binary, self.extra_env = binary, extra_env or {}
        self.failed_connects = 0

    def start(self, clean=True):
        if clean:
            forget_dns_profiles()
        for name, path in self.env.items():
            (path.parent if name.endswith("PATH") else path).mkdir(parents=True, exist_ok=True)
        self.start_only()
        self.cli("lan set block")
        self.cli("lockdown-mode set off")
        self.cli("auto-connect set off")
        self.cli("dns set default")
        self.cli("tunnel set ipv6 on")
        self.use_relay()

    def start_only(self):
        """Start with the settings it has, as after a crash."""
        settings = " ".join(f"-E {name}={value}" for name, value in {**self.env, **self.extra_env}.items())
        sh("systemctl reset-failed pp-daemon", check=False)
        sh(f"systemd-run --quiet --collect --unit=pp-daemon {settings} {BIN}/{self.binary} -v --disable-log-to-file")
        wait_for(lambda: self.state() != "unknown", 30, "the daemon to answer")

    def stop(self):
        self.cli("lockdown-mode set off", check=False)
        self.cli("disconnect --wait", check=False)
        sh("systemctl stop pp-daemon", check=False)

    def kill(self):
        sh("systemctl kill --signal=KILL pp-daemon")

    def cli(self, arguments, check=True, stdin=None):
        settings = " ".join(f"{name}={value}" for name, value in self.env.items())
        return sh(f"{settings} timeout 40 {BIN}/mullvad {arguments}", check, stdin)

    def use_relay(self, host=net.MULLVAD_ENDPOINT):
        private, _ = net.key("client-mullvad")
        self.cli(
            f"relay set custom {host} {net.WG_PORT} {net.key('pp-mullvad')[1]} {' '.join(net.MULLVAD_CLIENT)}"
            f" --v4-gateway {net.MULLVAD_GW4} --v6-gateway {net.MULLVAD_GW6}",
            stdin=private + "\n",
        )

    def state(self):
        # A warning about the missing account comes before the JSON.
        for line in self.cli("status --json", check=False).splitlines():
            if line.startswith("{"):
                return json.loads(line)["state"]
        return "unknown"

    def wait(self, state, seconds=40):
        wait_for(lambda: self.state() == state, seconds, f"Mullvad to be {state}")

    def connect(self):
        self.use_relay()
        for _ in range(3):
            self.cli("connect")
            wait_for(lambda: self.state() in ("connected", "error"), 40, "Mullvad to connect")
            time.sleep(0.5)
            if self.state() == "connected":
                return
            # Seen under NetworkManager, where Mullvad sometimes fails to set DNS. Counted, not hidden.
            self.failed_connects += 1
            self.disconnect()
            forget_dns_profiles()
        raise TimeoutError("Mullvad kept ending in its error state")

    def disconnect(self):
        self.cli("disconnect")
        self.wait("disconnected")

    def block(self):
        """The error state: a relay name that cannot be resolved."""
        self.use_relay("unresolvable.invalid")
        self.cli("connect")
        self.wait("error")

    def enter(self, state):
        {"connected": self.connect, "disconnected": self.disconnect, "error": self.block}[state]()


def forget_dns_profiles():
    """A killed daemon leaves its NetworkManager profile, and the next one cannot set DNS beside it."""
    for line in sh("nmcli -t -f UUID,NAME connection", check=False).splitlines():
        if line.endswith(":mullvad-dns"):
            sh(f"nmcli connection delete uuid {line.split(':')[0]}", check=False)


def wait_for(condition, seconds, what):
    end = time.time() + seconds
    while time.time() < end:
        if condition():
            return
        time.sleep(0.1)
    raise TimeoutError(f"gave up waiting for {what}")


def elements(ranges):
    return "{ " + ", ".join(ranges) + " }"


def to(address, end="daddr"):
    """The nft match for an address or range of either family."""
    return f"{'ip6' if ':' in address else 'ip'} {end} {address}"


def to_any(addresses):
    """One nft match per family that occurs."""
    families = (("ip", [a for a in addresses if ":" not in a]), ("ip6", [a for a in addresses if ":" in a]))
    return [f"{name} daddr {elements(members)}" for name, members in families if members]


class Krtek:
    """Applies one complete plan. Every attribute is an input the shared interface has to carry."""

    def __init__(self):
        self.path = "direct"  # or "nested": through Mullvad
        self.ranges4, self.ranges6 = net.HOME_RANGES4, net.HOME_RANGES6
        self.reserved = []  # Mullvad's own addresses, which win over every range
        self.unreachable = True  # routes that stay when the interface is gone
        self.firewall = True  # Krtek's own table
        self.nested_guard = True  # nested outer packets may only leave through Mullvad
        self.block_before_reroute = True  # the half in the output hook, which can tell the app
        self.block_after_reroute = True  # the half in postrouting, which knows the final interface
        self.check_source = True  # only the address the home server gave out may enter its tunnel
        self.mark_replies = True  # reverse path: mark the server's replies like Mullvad does
        self.skip_excluded = False  # "Excluded apps skip local rules"
        self.mark_excluded = False  # do Mullvad's marking of excluded apps, for when Mullvad is off
        self.rule_skips_mark = None  # routing rule ignores Mullvad's mark; None: as skip_excluded
        self.openings = "rules"  # in Mullvad's table: "rules", "ctmark" or None
        self.skip_openings = ()  # leave these out, to learn which are required
        self.local = []  # [(interface, address range)] allowed Local rules
        self.local_ranges = []  # every range a Local rule names, on any network
        self.resolvers = []  # this network's DNS servers, open to the forwarder's marked queries only
        self.advertised = []  # DNS servers the system or Mullvad hand out: apps' own queries there are redirected
        self.other_dns = "leave"  # apps' queries to any other DNS server: "leave" or "reject"
        self.marked_dns_only = True  # the opening for Mullvad's DNS is for the forwarder alone
        self.endpoint = net.HOME_ENDPOINT
        self.mtu = None
        self.forwarder_upstream = []  # [(interface, resolver)] the DNS forwarder may use
        self.wait_for_home = True  # off where home is expected not to work
        self._watch = None
        self.system = None  # the crate's process, while it does the work
        self.used_crate = False

    # WireGuard

    def mark(self):
        if self.used_crate:
            return native.DIRECT_MARK if self.path == "direct" else NESTED_MARK
        return MULLVAD_MARK if self.path == "direct" else NESTED_MARK

    def start_engine(self):
        private, _ = net.key("client-home")
        outer = f"[{self.endpoint}]" if ":" in self.endpoint else self.endpoint
        spec = f"{HOME_IFACE},{private},{net.key('pp-home')[1]},{outer}:{net.WG_PORT},{self.mark()},{self.home_mtu()}"
        sh(f"systemd-run --quiet --collect --unit=pp-engine {BIN}/private-paths-engine {spec}")
        wait_for(lambda: pathlib.Path(f"/sys/class/net/{HOME_IFACE}").exists(), 5, HOME_IFACE)
        self.configure_interface()

    def home_mtu(self):
        # 1500 minus IPv6 and WireGuard headers; nested, Mullvad's 1380 minus IPv4 and WireGuard.
        return self.mtu or (1420 if self.path == "direct" else 1320)

    def configure_interface(self):
        sh(f"ip link set {HOME_IFACE} mtu {self.home_mtu()} up")
        for address, prefix in zip(net.HOME_CLIENT, (32, 128)):
            sh(f"ip addr replace {address}/{prefix} dev {HOME_IFACE}")
        if self.used_crate:
            return  # The rest is the crate's.
        # Nothing may ask this interface for names or advertise on it.
        sh(f"sysctl -qw net.ipv6.conf.{HOME_IFACE}.accept_ra=0")
        for protocol in ("llmnr", "mdns"):
            sh(f"resolvectl {protocol} {HOME_IFACE} no", check=False)

    def stop_engine(self):
        sh("systemctl stop pp-engine", check=False)

    def kill_engine(self):
        sh("systemctl kill --signal=KILL pp-engine")
        wait_for(lambda: sh("systemctl is-active pp-engine", check=False) != "active", 5, "the engine to die")

    # Routing

    def apply_rules(self):
        """Put Krtek's rule ahead of Mullvad's.

        Without a priority the kernel places a rule before all but `local`, which is
        what Mullvad relies on too. So whoever is added last wins, and this must run
        after every time Mullvad creates its rules.
        """
        if self.used_crate:
            return
        skips = self.skip_excluded if self.rule_skips_mark is None else self.rule_skips_mark
        selector = f"not fwmark {MULLVAD_MARK}" if skips else ""
        for family in ("-4", "-6"):
            old = own_rules(family)
            sh(f"ip {family} rule add {selector} table {KRTEK_TABLE}")
            sh(f"ip {family} rule add fwmark {DNS_DIRECT_MARK} table main")
            for line in old:
                sh(f"ip {family} rule del priority {line.split(':')[0]}")

    def apply_blocks(self):
        """Routes to nowhere, for when the tunnel's are gone."""
        if self.used_crate:
            return
        for family, ranges in (("-4", self.ranges4), ("-6", self.ranges6)):
            for prefix in ranges if self.unreachable else []:
                sh(f"ip {family} route replace unreachable {prefix} table {KRTEK_TABLE} metric 4096")

    def apply_reserved(self):
        if self.used_crate:
            return  # Cut out of the plan's ranges.
        for address in self.reserved:
            # "throw" ends the lookup in this table only, so Mullvad's rules decide.
            sh(f"ip {'-6' if ':' in address else '-4'} route replace throw {address} table {KRTEK_TABLE}")

    def apply_routes(self):
        if self.used_crate:
            return
        source4, source6 = net.HOME_CLIENT
        for family, source, ranges in (("-4", source4, self.ranges4), ("-6", source6, self.ranges6)):
            for prefix in ranges:
                if self.unreachable:
                    sh(f"ip {family} route replace unreachable {prefix} table {KRTEK_TABLE} metric 4096")
                sh(f"ip {family} route replace {prefix} dev {HOME_IFACE} src {source} table {KRTEK_TABLE} metric 10")

    # Firewall

    def table(self):
        """Krtek's own table: it only ever narrows what may leave."""
        home4, home6 = elements(self.ranges4), elements(self.ranges6)
        excluded = f"ct mark {net.MULLVAD_EXCLUDED_CT_MARK} accept" if self.skip_excluded else ""
        block = f"""
            ip daddr {home4} oifname != "{HOME_IFACE}" counter VERDICT
            ip6 daddr {home6} oifname != "{HOME_IFACE}" counter VERDICT
        """
        if self.nested_guard:
            block = f'meta mark {NESTED_MARK} oifname != "{MULLVAD_IFACE}" counter VERDICT\n' + block
        if self.check_source:
            # A socket opened before the plan keeps its old address, even Mullvad's.
            source4, source6 = net.HOME_CLIENT
            block = (f'oifname "{HOME_IFACE}" ip saddr != {source4} counter VERDICT\n'
                     f'oifname "{HOME_IFACE}" ip6 saddr != {{ {source6}, fe80::/10 }} counter VERDICT\n') + block
        # In a chain of its own: flushing it withdraws every Local permission at once.
        # By index, so that an interface created again under the same name is not trusted.
        allowed = "".join(f'oif "{iface}" {to(prefix)} accept\n' for iface, prefix in self.local)
        if self.local_ranges:
            block = "jump local\n" + "".join(f"{match} counter VERDICT\n" for match in to_any(self.local_ranges)) + block
        for match in to_any(self.resolvers):
            block = f"meta mark {DNS_DIRECT_MARK} {match} {DNS} accept\n" + block
        replies = ""
        if self.mark_replies and self.path == "direct":
            replies = f"{to(self.endpoint, 'saddr')} udp sport {net.WG_PORT} meta mark set {MULLVAD_MARK}"
        for match in to_any(self.reserved):
            block = f'{match} oifname "{MULLVAD_IFACE}" accept\n' + block
        ctmark = ""
        if self.openings == "ctmark":
            ctmark = f"""
              oifname "{HOME_IFACE}" ct mark set {net.MULLVAD_EXCLUDED_CT_MARK}
              {to(self.endpoint)} udp dport {net.WG_PORT} meta mark {MULLVAD_MARK} ct mark set {net.MULLVAD_EXCLUDED_CT_MARK}
            """
        excluding = ""
        if self.mark_excluded:
            excluding = f"""
            chain excluded {{ type route hook output priority mangle; policy accept;
              meta cgroup {EXCLUDED_CGROUP} ct mark set {net.MULLVAD_EXCLUDED_CT_MARK} meta mark set {MULLVAD_MARK}
            }}
            chain source {{ type nat hook postrouting priority srcnat; policy accept;
              oifname != "lo" ct mark {net.MULLVAD_EXCLUDED_CT_MARK} masquerade
            }}"""
        redirected = ""
        if self.advertised:
            # Address translation only looks at new connections. One that was open before
            # still points at the server itself, so whatever does is refused below.
            redirected = "".join(
                f"meta mark != {DNS_MARKS} {match} {protocol} dport 53 dnat {family} to {forwarder}\n"
                for match in to_any(self.advertised) for protocol in ("udp", "tcp")
                for family, forwarder in [("ip6", net.FORWARDER6) if match.startswith("ip6") else ("ip", net.FORWARDER4)])
            if self.skip_excluded:
                redirected = f"ct mark {net.MULLVAD_EXCLUDED_CT_MARK} return\n" + redirected
            block = "".join(f"meta mark != {DNS_MARKS} {match} {DNS} counter VERDICT\n" for match in to_any(self.advertised)) + block
        if self.other_dns == "reject":
            for match in "ip daddr != 127.0.0.0/8", f"ip6 daddr != {{ ::1, {net.FORWARDER6} }}":
                block = f'meta mark != {DNS_MARKS} oifname != "{HOME_IFACE}" {match} {DNS} counter VERDICT\n' + block
        # First of all, or a rule below would still decide for an excluded app.
        block = f"{excluded}\n{block}"
        late = block.replace("VERDICT", "drop") if self.block_after_reroute else ""
        rejected = block.replace("VERDICT", "reject") if self.block_before_reroute else ""
        return f"""
          table inet krtek-private {{
            chain local {{
              {allowed}
            }}
            {excluding}
            chain names {{ type nat hook output priority dstnat; policy accept;
              {redirected}
            }}
            chain replies {{ type filter hook prerouting priority mangle; policy accept;
              {replies}
            }}
            chain openings {{ type filter hook output priority mangle + 1; policy accept;
              {ctmark}
            }}
            chain output {{ type filter hook output priority filter; policy accept;
              oifname "lo" accept
              {rejected}
            }}
            chain forward {{ type filter hook forward priority filter; policy accept;
              {rejected}
            }}
            chain leaving {{ type filter hook postrouting priority srcnat - 10; policy accept;
              oifname "lo" accept
              {late}
            }}
          }}"""

    def apply_firewall(self):
        """Replace the table in one transaction, so there is no moment without it."""
        if self.system:
            self.system.restrict(self)
        if self.used_crate:
            return
        if self.firewall:
            sh("nft -f -", stdin="table inet krtek-private {}\ndelete table inet krtek-private\n" + self.table())

    def opening_rules(self):
        """What Mullvad's table has to accept, by name."""
        endpoint, port = self.endpoint, net.WG_PORT
        rules = {
            "home-out": f'output oifname "{HOME_IFACE}"',
            "home-in": f'input iifname "{HOME_IFACE}" ct state established,related',
        }
        if self.path == "direct":
            rules["carrier-out"] = f"output {to(endpoint)} udp dport {port} meta mark {MULLVAD_MARK}"
            rules["carrier-in"] = f"input {to(endpoint, 'saddr')} udp sport {port} ct state established"
        for number, (iface, prefix) in enumerate(self.local):
            rules[f"local-out-{number}"] = f'output oifname "{iface}" {to(prefix)}'
            rules[f"local-in-{number}"] = f'input iifname "{iface}" {to(prefix, "saddr")} ct state established,related'
        for number, (iface, resolver) in enumerate(self.forwarder_upstream):
            for proto in ("udp", "tcp"):
                marked = f"meta mark {DNS_TUNNEL_MARK} " if self.marked_dns_only else ""
                rules[f"dns-{proto}-{number}"] = f'output oifname "{iface}" {marked}{to(resolver)} {proto} dport 53'
        if self.advertised:
            # A redirected query keeps its old interface in this hook, so `oif "lo" accept` misses it.
            for proto in ("udp", "tcp"):
                rules[f"redirected-{proto}-4"] = f"output {to(net.FORWARDER4)} {proto} dport 53"
                rules[f"redirected-{proto}-6"] = f"output {to(net.FORWARDER6)} {proto} dport 53"
        return {name: rule for name, rule in rules.items() if name not in self.skip_openings}

    def apply_openings(self):
        """Put the openings into Mullvad's table. Does nothing without its table."""
        if self.system:
            self.system.apply(self)
        if not self.used_crate and self.openings == "rules":
            insert_openings(self.opening_rules())

    def in_step(self):
        """Whether Krtek's rule is first and its openings are in Mullvad's current table."""
        ordered = all(first(sh(f"ip {family} rule show").splitlines()) for family in ("-4", "-6"))
        table = sh("nft list table inet mullvad", check=False)
        opened = not table or self.openings != "rules" or 'comment "krtek' in table
        return ordered, opened

    def follow_mullvad(self):
        """Stand in for the hook that would apply both in Mullvad's own step."""
        stop = threading.Event()

        def run():
            while not stop.wait(0.1):
                try:
                    if self.system:
                        self.system.follow_mullvad(self)
                        continue
                    ordered, opened = self.in_step()
                    if not ordered:
                        self.apply_rules()
                    if not opened:
                        self.apply_openings()
                except RuntimeError:
                    pass  # Mullvad replaced its table underneath; look again.

        self._watch = (stop, threading.Thread(target=run, daemon=True))
        self._watch[1].start()

    def stop_following(self):
        if self._watch:
            self._watch[0].set()
            self._watch[1].join()
            self._watch = None

    # Plan lifecycle

    def up(self):
        """Block first, then open: no step leaves a range unprotected."""
        if native.can_do(self):
            self.system, self.used_crate = native.System(), True
        self.apply_firewall()
        self.apply_reserved()
        self.apply_blocks()
        self.apply_rules()
        # Before the engine: a rejected first handshake is only retried seconds later.
        self.apply_openings()
        self.start_engine()
        self.apply_routes()
        if self.wait_for_home:
            wait_for(carrier_up, 12, "home to answer")
        if self.system:
            native.switch_off(self)

    def crash(self):
        """Krtek dies: the crate with it, and what it set stays."""
        if self.system:
            self.system.kill()
            self.system = None

    def refresh(self):
        """Apply the current plan again after an input changed."""
        self.apply_firewall()
        self.apply_reserved()
        self.apply_rules()
        self.apply_openings()

    def down(self):
        self.stop_following()
        self.stop_engine()
        if self.used_crate:
            native.clear(self)
            return
        for family in ("-4", "-6"):
            for line in own_rules(family):
                sh(f"ip {family} rule del priority {line.split(':')[0]}", check=False)
            sh(f"ip {family} route flush table {KRTEK_TABLE}", check=False)
        self.openings, self.skip_openings, saved = "rules", tuple(self.opening_rules()), (self.openings, self.skip_openings)
        self.apply_openings()  # removes the stale ones and adds none
        self.openings, self.skip_openings = saved
        sh("nft delete table inet krtek-private", check=False)
        if native.ENABLED:
            native.clear(self)  # Of a check that stopped halfway.


def insert_openings(rules):
    """Insert at the top, so ahead of Mullvad's DNS block. Does nothing without its table."""
    listing = sh("nft -a list table inet mullvad", check=False)
    if not listing:
        return
    stale, chain = [], None
    for line in listing.splitlines():
        words = line.split()
        if words[:1] == ["chain"]:
            chain = words[1]
        elif 'comment "krtek' in line:
            stale.append(f"delete rule inet mullvad {chain} handle {words[-1]}")
    fresh = [
        f'insert rule inet mullvad {rule.split(" ", 1)[0]} {rule.split(" ", 1)[1]} accept comment "krtek {name}"'
        for name, rule in rules.items()
    ]
    sh("nft -f -", stdin="\n".join(stale + fresh) + "\n")


def first(rules):
    """Whether Krtek's rule comes before all of Mullvad's in a listing of routing rules."""
    mullvad = [at for at, line in enumerate(rules) if "suppress_prefixlength" in line or f"lookup {MULLVAD_TABLE}" in line]
    ours = [at for at, line in enumerate(rules) if f"lookup {KRTEK_TABLE}" in line]
    return not mullvad or bool(ours and ours[0] < min(mullvad))


def own_rules(family):
    return [line for line in sh(f"ip {family} rule show").splitlines() if any(word in line for word in net.KRTEK_RULES)]


def clean_up():
    """Leave nothing of Krtek's behind, whatever state a failed check stopped in."""
    krtek = Krtek()
    krtek.down()
    sh("systemctl stop pp-forwarder pp-engine; systemctl reset-failed 'pp-*'", check=False)
    sh(f"ip link del {HOME_IFACE}", check=False)


def carrier_up():
    """The keepalive is one second, so a working tunnel answers a ping at once."""
    return "1 received" in sh(f"ping -c1 -W1 {net.HOME_DEVICE4}", check=False)
