# Split tunneling

Split tunneling allows excluding selected apps from the VPN tunnel. These apps will communicate with the network as if Mullvad VPN was disconnected or not even running.

On Krtek Android, optional disconnected Local capture is an exception to that
description; see the Android section below. Ordinary full-tunnel exclusion is
unchanged.

## Vocabulary

* **Split tunneling** - The name of the feature.
* **Excluded app** - An app that only communicates outside of the VPN tunnel.
* **Included app** - An app that only communicates inside the VPN tunnel (when the tunnel is up).
  This is the default for all apps until they have been explicitly excluded.
* **To exclude** - The act of enabling split tunneling for a specific app, excluding its traffic
  from the VPN tunnel.
* **To include** - The act of disabling split tunneling for a specific app, including its traffic
  in the VPN tunnel again.

## DNS

DNS is a bit problematic to exclude properly. Ideally DNS requests from excluded apps would
always go outside the tunnel, because that's what they would have done if Mullvad was disconnected
or not running. But this is very hard/impossible to achieve on some platforms.
One reason for this is that on some operating systems, programs call into a system service
for name resolution. This system service will then perform the actual DNS lookup.
Since all DNS requests then originate from the same process/system service, it becomes hard
to know which ones are for excluded apps and which ones are not. Because the DNS service is not
excluded, DNS lookups **will fail** in the connecting, disconnecting, and error
[states](architecture.md) whenever they must be sent through a tunnel.

Some definitions of terms used later to describe behavior:

* **In tunnel** - DNS requests are sent in the VPN tunnel. Firewall rules ensure they
    are not allowed outside the tunnel for non-excluded apps*.
* **Outside tunnel** - DNS requests are sent outside the VPN tunnel. Firewall rules ensure
    they cannot go inside the tunnel*.
* **LAN** - Same as **Outside tunnel** with the addition that the firewall rules ensure
    the destination can only be in private non-routable IP ranges*.

* **Default DNS** - Custom DNS is disabled. The app uses the VPN relay server (default gateway)
    as the DNS resolver.
* **Private custom DNS** - Custom DNS is enabled and the resolver IP is in a private IP range.
* **Public custom DNS** - Custom DNS is enabled and the resolver IP is not in a private IP range.
* **System DNS** - Means the DNS configured in the operating system (or given by DHCP).

*: On platforms where we have custom firewall integration. This is currently on desktop operating
  systems, and not mobile.

### Desktop platforms (Windows, Linux, and macOS)

| In-app DNS setting | Normal & Excluded app                          |
|-|------------------------------------------------|
| **Default DNS** | In tunnel (to relay)                           |
| **Private custom DNS** (e.g. 10.0.1.1) | LAN (to 10.0.1.1)<br/>**macOS**: Not supported |
| **Public custom DNS** (e.g. 8.8.8.8) | In tunnel (to 8.8.8.8)                         |

In other words: Normal and excluded processes behave the same. This is because DNS is typically
handled by a service, e.g. DNS cache on Windows or systemd-resolved's resolver on Linux, which is
not an excluded process.

For the sake of simplicity and consistency, requests to public custom DNS resolvers are also sent
inside the tunnel when using a plain old static `resolv.conf`, even though it is technically
possible to exclude public custom DNS in that case. For excluded apps that ask a DNS server by
themselves, see [Krtek on Linux](#krtek-on-linux).

### Android

| In-app DNS setting | Normal app | Excluded app |
|-|-|-|
| **Default DNS** | In tunnel (to relay) | Outside tunnel (to system DNS) |
| **Private custom DNS** (e.g. 10.0.1.1) | LAN* (to 10.0.1.1) | Outside tunnel (to system DNS) |
| **Public custom DNS** (e.g. 8.8.8.8) | In tunnel (to 8.8.8.8) | Outside tunnel (to system DNS) |

*: The "Local network sharing" option must be enabled to actually allow access to these IPs.
Otherwise DNS won't work.

For ordinary full-tunnel traffic, excluded apps behave as if there was no VPN
tunnel running at all, subject to Android's block-without-VPN setting.

Krtek's `Excluded apps skip local rules` switch defaults to ON, including old
settings without the field. ON also excludes those apps from Partial Local
capture; this skips Krtek's handling, not all direct LAN access. Explicit OFF
includes them in Partial so eligible destinations can use Local's protected,
physical-network-bound path. A retained Partial before target parameters follows
the same preference. Full Connecting/Connected and Error/safe capture still use
Mullvad's exclusions in either position. Turning split tunneling off makes its
effective exclusion list empty, regardless of stored package names.

The switch saves immediately with a connection-drop warning. Changing Partial
coverage, or moving between full and Partial with different coverage, can make
Android close existing sockets. The preference alone neither creates capture
without enabled Local routes nor forces a reconnect for an unchanged full
profile. It adds no DNS resolver or name-routing behavior; the connected DNS
table above is unchanged.

### Krtek on Linux

The same switch decides whether excluded apps use local rules, the WireGuard tunnel and
split DNS while Mullvad is disconnected. While Mullvad is on, or tries to connect, they
never do. Names that an excluded app asks a system service for, or Krtek's own DNS server,
are looked up as for every other app, listed ones at home. What it asks any other DNS server
by itself skips split DNS while Mullvad is on or tries to connect, and also while Mullvad is
disconnected if the switch is on. That can also be the server in `/etc/resolv.conf`: when
another program has port 53, Krtek leaves that file alone.

Each VPN has excluded apps of its own. One that is excluded in Krtek is an ordinary app for
another VPN, such as the Mullvad VPN app, and goes into that one's tunnel or is blocked by it.
The other way round it is the same.

## Other limitations

Several limitations exist that relate to interprocess communication. An app is excluded if its path
is excluded or if its parent process is excluded. This can be problematic at times. For example,
opening a browser often typically tells the existing browser instance to open a new window, which
means the "excluded" status is not inherited.

On Linux, especially, where split tunneling isn't path-based at all, this means that the new browser
window will be forked off from a process that isn't excluded.

This model also implies other potentially unexpected behavior. For example, clicking a link in an
excluded app may (if there's no existing browser instance) open a browser window that _is_
unexpectedly excluded, simply because the parent is excluded.

The limitations due to IPC are perhaps especially noticeable on macOS, since WebKit relies on other
processes to render web pages. This means that many browsers, including Safari, cannot be excluded
from the VPN.
