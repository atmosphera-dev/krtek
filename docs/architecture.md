


# Mullvad VPN app architecture

This document describes the code architecture and how everything fits together.

For security and anonymity properties, please see [security](security.md).

Some components have specific documentation that go into greater detail:

- [winfw](../windows/winfw/README.md)

## Mullvad vs talpid

Explain the differences between these layers and why the distinction exists.
My thought was that after this section every aspect of the app is explained
under either the Mullvad or the Talpid header. So it's clear which part they
belong to. I yet don't know if this makes sense though.

## The daemon
The client consists of two main parts - the daemon and the GUI, but there's also a CLI. The daemon
is the process that's responsible for upholding the security guarantees of the client, it consists
of an actor system so that it can drive many processes asynchronously, allowing for a multiplicity
of clients.

<img src="diagrams/daemon-components.png">

The daemon receives commands from the [front-ends](#frontends) (GUI and CLI) via the management
interface and these are serviced asynchronously via the daemon, often interacting via various other
components during and after the RPC has been finished. There are various dependencies between the
different components and it's important to ensure no deadlocks occur, and some executions flows that
provide essential behavior can be hard to trace.

<img src="diagrams/update-relay-constraints.png">


## Mullvad part of daemon

### Frontend <-> system service communication
This is done via GRPC ([here's](../mullvad-management-interface/proto) the relevant proto files)
over a Unix domain socket on desktop platforms and via a JNI on Android. In both cases, the
frontends end up sending a message to the daemon that it then services. The servicing of any
message must never block any other message. Frontends can also subscribe to messages from the
daemon, to receive updates about the tunnel state, new settings, new relay lists, version
information and device events.


### Talking to api.mullvad.net.
Reaching the API is done via a direct TLS connection to the API host or via a shadowsocks bridge, to
increase censorship resistance. There are multiple components that interact with the API in an
asynchronous fashion, so to manage them all, there's an actor that specifically deals with sending
REST requests to the API.

The API must be reachable in secured states even if a tunnel is not up, so the API runtime interacts
with the [tunnel state machine](#tunnel-state-machine) to send over the currently used API endpoint.
This can be a source of deadlocks, so no actor should ever be blocked by an API request if the TSM
relies on it to change states.

All API requests can be dropped in flight to allow for resetting the connection whenever a tunnel is
established. The API requests can also be blocked when in the offline state or when it's assumed
that the user hasn't used our client for a period of time.

### Selecting relays
See [this document](relay-selector.md).

### Private paths

Krtek sends private traffic over Local rules and a WireGuard tunnel ("Home"),
with split DNS for private names. The decisions belong to the
`krtek-private-paths` crate, which every platform can build: it has no platform
conditions, sockets, tasks or gRPC types, and `talpid-*` crates never depend on
it. The settings and observation types it works on are in `mullvad-types`, with
no platform numbers in them. The daemon converts what the platform reports,
saves settings, keeps the locks that make a withdrawal immediate, and moves the
packets. See [Android](#android-1) for how that works there.

Both WireGuard engines are in `talpid-wireguard` and share `home_carrier`: endpoint lookup
inside Mullvad, sizes, address families, timers, AmneziaWG and the outer datagrams. On
Android, `home_tunnel` takes packets from the broker. On Linux, `home_native` owns a TUN
device and an ordinary socket. It asks its caller to open routes and firewall before each
connection sends, and connects again by itself when the network, the endpoint's address or
Mullvad's tunnel changes. Through Mullvad, the socket is bound to Mullvad's interface, so its
packets have no other way out even if routes and firewall are wrong. One engine per key: the
old one is stopped and joined first.

Both ask a server that does not answer in pauses of one minute at first and 15 minutes at most
(`home_carrier::patience`), and one that nobody has used for 15 minutes whether it is still there.
An app that uses the tunnel is not kept waiting for the end of a pause. On Linux, neither is a
network that comes back or a system that wakes up (`home_native::search`). Two clocks tell
a sleep, because one of them stands still. In a light sleep both can go on, so systemd-logind is asked
too, if it is there (`SleepWatch`, `talpid_dbus::logind`). Whoever tells it first, a sleep counts once.

On Linux the WireGuard keys are in `wireguard-keys` in the settings directory, in files that
only root can read (`FileVault`), not in `settings.json`. Resetting the settings deletes them.

Each import stores its keys under a new ID. Keys that no tunnel uses are deleted after an import,
and at a start whose settings file could be read. The copy of the settings and a kept damaged file
count too: as long as one of them names a key, or can't be read, the key stays. Android's
`HomeTunnelVault` follows the same rules.

An AmneziaWG tunnel is imported, saved and checked on Linux as [on Android](#home-tunnel-settings),
and the engine carries out its settings, directly and through Mullvad. `into_runtime` is the only
way from a saved tunnel to an engine. It fails if the settings can't be read or don't belong to the
keys, and then no engine starts.

Keys that are gone or damaged can only be imported again, and the status says so. If the file is there
and can't be read, it is read again three times within ten seconds, then every five minutes and at
every change of the settings, the networks or Mullvad. After the first ten seconds the status names
the problem. No engine runs meanwhile. The ranges are blocked as without a tunnel.

While the tunnel doesn't connect, `HomeTunnelStatus.problem` says why with a fixed word, never with
a name, an address or a key. The engine's words are in `home_native::Problem`; "no answer" comes once
the search counts the server as silent. The state stays what it is, so an app that doesn't know the
field shows the same as before.

#### Home

The conditions of the WireGuard tunnel are groups. All parts of a group have to match (a kind of network
or a Wi-Fi name, and a range), and one group is enough. Older versions and clients get the closest old
form of the groups, a list of names and a list of ranges, which pauses the tunnel at least where the
groups do. Only "Ethernet" and "any Wi-Fi" without a range are missed on a network that gives this
machine no IPv4 address, because the old form can't say them: an older version connects the tunnel there.

A client that sends no groups keeps the saved ones as long as it leaves the old form alone
(`keep_condition_groups`). In the policy that it expects to be saved, missing groups are not filled in:
they could have changed since the client has looked, with the same old form. Then its change is refused.
An app that doesn't show groups, but can meet them, has to return the policy as it has read it.

One look at the conditions and the network (`HomeConditions::look`) says two things: what the tunnel
does (`HomeConditionDecision`), and where this machine is (`HomePresence`). Whether the tunnel is on
makes no difference to the second.

| Where | Ranges of the tunnel |
|---|---|
| A group of "pause on these networks" matches: this is home | Directly into the network that matched, also while the tunnel is off |
| No group matches, or nobody can tell | Into the tunnel, or blocked |
| "Connect only on these networks" | Into the tunnel, or blocked. Not being on one of them doesn't say that this is home |

At home, a range is a `Path::Local` like that of a Local rule, with everything that belongs to it:
past Mullvad's firewall, only on that one connection, and closed by the kernel when the network changes.
"Local network sharing" makes no difference to it. As with a Local rule, that is only for private
addresses. Public ones in the ranges stay blocked, because the router would send them to the internet,
past Mullvad. `LocalNetworkStatus.ranges_direct` says that it is so.

At home, the listed names of the tunnel are looked up as without Krtek: by the DNS servers that this
network hands out, in their order, and what one says counts. The server in the settings belongs to the
tunnel and is only asked there.

| The network hands out | Listed names |
|---|---|
| A private server, in a range or not | That one, also while Mullvad is on |
| Only public ones, or none | `Listed::LikeOthers`: nothing special. Mullvad answers them while it is on, else the system's server |
| Nothing private so far, and not known for certain | They wait for an answer, for about a second after a change |
| Not read since the last change, so what is known is of the network before | The same |

These questions have a way of their own (`Way::Home`), only for their mark: a route in the table of the
mark, rules in both firewall tables, and the gate that closes with the network. So a Local rule that sends
the server's address into another network at the same time makes no difference to them, and nothing else
gets to the server because of them. A server that a VPN has brought along and this machine itself don't
count as servers of the network. `LocalNetworkStatus.split_dns_answers` says who is asked.

Android decides with the same crate and keeps its ranges blocked (`RangesAtHome::Blocked`): its data path
has no gate that closes with the network.

#### The system layer on Linux

The `krtek-native-paths` crate brings the system to one `SystemPlan`: every
private range with its path, the WireGuard tunnel, and Mullvad's state. It knows
no settings and starts no tunnel. Names and numbers are in its `names.rs`.

- **The firewall table holds the ranges.** Its own nftables table (`krtek-private`)
  refuses private ranges in the output and forward hooks, and again in
  postrouting, where a packet's real interface and source are known.
- **Unreachable routes are a second line, not a second block.** The crate's own routing
  table has one under every range. While the firewall table is missing they stop ordinary
  programs, but not one that has bound its socket to an interface. For such a socket, IPv4
  takes a destination without a usable route as being directly on the link
  (`ip_route_output_key_hash_rcu`). IPv6 only accepts routes of that interface, so it skips
  the unreachable one, which belongs to `lo`, and goes on to the main table
  (`rt6_score_route`). Seen in the source of Linux 6.12 and 6.18, and in the test
  `routes_do_not_stop_a_socket_that_is_bound_to_an_interface`.
- **Permissions are exact.** Into the tunnel go only private ranges, only from
  the addresses the server gave out. Outer packets carry a mark of their own and
  go only to the server, directly or through Mullvad, as the plan says.
- **`restrict` before `apply`.** `restrict` only takes away and is done when it
  returns, also with packets that had passed the firewall and still waited for a
  hardware address. `apply` blocks first, then adds rules, routes and openings. What
  leaves before its route is there would lose its answer (`rp_filter`). An older
  plan can't open what a newer one has closed. After an error the ranges stay
  blocked and it is tried again.
- **The main table belongs to Mullvad's code.** What has to be open there is
  handed over as `Openings`. A packet passes when both tables agree. The main
  table can't be changed while Mullvad's interface is missing; the crate's own
  table blocks by itself meanwhile, and the change is tried again.
- **Rules come before Mullvad's.** The crate puts its routing rules first and
  hands them to the route manager (`set_first_rules`), which keeps them there
  when Mullvad connects. The crate also notices when its rules, routes or table
  are changed by others, says so in its status, and puts them back.
- **What goes past Krtek takes the way that it would take without Krtek.** Excluded apps, the
  WireGuard tunnel's own packets when they do not go through Mullvad, and the forwarder's
  questions to a network's DNS server have marks from one block of four numbers. One rule
  keeps the block out of the private paths, another one out of Krtek's tunnel to Mullvad.
  After that, the rules of others count. So with another VPN that has the default route,
  these packets go through that one, like those of any app.
- **Excluded apps skip all of it**, if the user wants that and always while Mullvad is
  on, as on Android. They are known by the marks that Mullvad gives them, and while
  Mullvad is off the crate gives them the same ones. Their packets get the source address
  that belongs to their route, and never enter the tunnel.
- **A crash leaves the blocks.** Only `clear` removes them.
- **When another program removes or changes the table**, for example with
  `nft flush ruleset`, the kernel's message about it wakes the worker (`Watcher` in
  `krtek-netfilter`). Since Linux 6.9 nobody else can: see "Firewall integration". The worker
  writes the whole table again at once, or 100 ms after its last repair if two programs keep
  undoing each other. If the kernel had to drop messages, the worker is told that too, and
  writes the table as well. Until it is back, only the routes stand in the way.
  Meanwhile `Status` is `NotApplied` without a reason, and the log has a warning. The app and
  the command line don't call this "not protected": they do so once writing it has failed.
  Then it is tried again every second.
- **Asking the kernel and hearing about changes are two connections** (`krtek-netlink`, also used
  by the route manager in `talpid-routing`). The kernel drops what doesn't fit into a connection's
  buffer. An answer among the changes would be lost, and whoever waits for it would wait for ever.
  A request without an answer for ten seconds is an error, and it is tried again like any other.
  When changes were dropped, those from before are thrown away and the receiver gets `Missed`: then
  the crate compares everything with the plan, and the route manager reads the interfaces again.
- **"Not protected"** is what the status says when the system refuses the firewall table, so that
  ranges are not blocked (`ranges_held` in `Status`, `unprotected` in `LocalNetworkStatus`). The
  routes don't count. A change that fails leaves the old table in place. So the ranges in it
  count as held, until somebody else has changed it.

#### Local rules on Linux

`Path::Local` sends a range directly into the network that the machine is on. It
belongs to one connection (`Confirmed`), not to an interface or its name: the
access point and time of association, or for a cable how often it lost its
carrier, and the kernel's own count of such changes.

- **The kernel closes it.** Small programs (`linux/guard`) count every step
  towards another connection, on Wi-Fi before anything is sent to the new access
  point. A gate on the interface stops packets for local ranges unless the count
  is the approved one. The count is read first, then the network is looked at. So
  a change that nobody has noticed is closed too.
- **No compiler and no loader library.** The programs are written as instructions
  in `program.rs`. `bpf.rs` loads them, and `btf.rs` finds functions and fields in
  the running kernel. `aya` can't attach to a module, and `libbpf` needs a C
  compiler for BPF. They are loaded once `Guard::set_needed` says so, and stay until
  the service ends. While nobody needs them, they have no interface to look at.
- **Nobody waits for the kernel to attach them or to take them off.** To take a program
  off a function, the kernel waits until every thread of the whole machine has paused or
  left the kernel (`synchronize_rcu_tasks`), and holds its locks for such programs. That
  takes a tenth of a second for each, or minutes if one thread has much to do there, and
  nobody can interrupt it, not even by killing the service. Until it is over, no other
  program can be loaded or attached there. Up to Linux 6.9 attaching waits by itself too.
  On x86-64 none of this waits since Linux 7.0.
  So taking them off is left to a thread of the kernel (`Links` in `bpf.rs`), and a thread
  of its own loads and attaches them. Before that is done, the network is not confirmed
  (`with_counts`, `awaits_count`), so its ranges stay closed. Those for Wi-Fi stay as long
  as there is a Wi-Fi interface, connected or not. What is left: a service that ends
  while its thread waits there is only gone when the kernel is done.
- **Only known devices.** The gate remembers which hardware addresses were told
  since the last change, and lets packets through to those. A device also tells its own when it
  asks for that of this machine, for which the kernel has a function of its own (`neigh_event_ns`).
- **"Best effort"** is what `LocalGuard` says when the kernel can't count: before
  Linux 6.6 (no gate either), without type information, with other names in its
  Wi-Fi code, or for a bond or a bridge with several cables. The status and
  `krtek local-network list` say it with the reason. Krtek then closes when it notices a change. Cards that
  change access points in their firmware tell the kernel afterwards, which nobody
  can guard.
- **A crash closes them.** The permission is a mark that a table of its own
  (`krtek-private-local`) sets, and the kernel removes that table with the process,
  before it removes the guard (see `Socket` in `owned_table.rs`).
- **DNS stays Mullvad's.** Its firewall opens a local range for everything but
  port 53. Only the DNS forwarder's mark may ask a server there.
- **Decision and connection come from one look.** The daemon hands on each new plan
  together with the networks that it was made from, under the lock of the policy. So a
  range is only opened for the connection whose name and routes were looked at, and only
  from a look that asked the kernel for its counts (`Networks::with_counts`).
- **No tunnel starts for a network without an address** (`Networks::awaits_address`). NetworkManager
  sets the route up to 0.2 s before the address, and until then home looks like any other network. A
  link that borrows its address never gets one, so nobody waits for more than two seconds.
- **The state of a rule** follows from the decision for its own addresses
  (`Ranges::local_rules`), since a computer is often on several networks. It is in use
  only while something is open.
- **Excluded apps** that skip private paths pass the gate, too.

A network can also have a range that is private and not permitted there. Its
devices stay blocked, but it still carries the internet: `reverse_path.rs` lets
the router's own messages in when the kernel checks the way back (`rp_filter`).
While the firewall table is refused, that is only its questions for this machine's
hardware address. They are enough for the internet, but the network can't renew the
machine's address or say that a packet is too big.

#### Split DNS on Linux

`DnsForwarder` in the same crate is a DNS server on this machine. Its `DnsPlan`
says who answers listed names and who answers all others. What it does with a
message is the code that Android uses (`krtek-dns`, and the verdicts in
`krtek-private-paths`).

- **A name has one way or fails.** Each query is sent from a socket that is bound
  to the interface of its way: the WireGuard tunnel, a local network, or Mullvad's
  tunnel. Only the question to a network's own server is not bound. It goes where the
  system sends that of any app, so into another VPN that has the default route.
- **With systemd-resolved, Krtek claims only the listed names** (`ClaimedNames` in
  `talpid-dns`). Its link `krtek-names` is no default route for DNS, so systemd-resolved
  decides about all other names as without Krtek, also with another VPN or servers in
  `resolved.conf`. While Mullvad is on, the link claims every name, and the listed ones
  besides. Where something else manages DNS, the forwarder gets every name.
- **A redirected question goes on to the server it was sent to**, which the kernel remembers
  (`dns/origin.rs`). Only listed names go elsewhere. The forwarder sends it the way of any app.
- **systemd-resolved may only ask where no listed name can go** (`resolved_gate.rs`). It asks
  everybody who has the closest claim to a name. On port 53 the forwarder gets all of its
  questions, whatever the server, and while names are listed also those to other ports that are
  never encrypted. Nobody can look into the others, so there the firewall
  refuses each server with the same or a closer claim than Krtek's. The claims can change at
  any time, so nothing is open by default: only servers that are known, and only for the run
  of systemd-resolved (its control group) that was seen with Krtek's claims to every listed name.
  Krtek changes its claims itself, too. From before it does until systemd-resolved has accepted
  that, what was seen earlier does not count (`Placing`). So nothing is open while the service
  starts, or while split DNS is turned off and on again, however long systemd-resolved takes.
  When the service starts and nobody has left claims, connections of systemd-resolved are held
  back until they are there. Refusing them would make it repeat each lookup at once, up to 24 times,
  and with many lookups it has no time for the claims. Then they are reset until each one has
  tried again, or a lookup from before would go on. Only after that servers are open (`Start`).
  The same goes for names that Krtek takes back and that are wanted again before split DNS is
  off: systemd-resolved may read a question from before only when nobody has a claim to it.
  Where the listed names are nothing special, Krtek claims none while Mullvad is off. Then
  systemd-resolved chooses for them by the user's settings, such as an encrypted server for the system.
  A lookup stays
  with the server that it began with, for up to two minutes. So a server stays closed that
  long after its claim has ended, or until systemd-resolved runs anew. Other programs may
  use the same servers. `docs/split-dns.md` says what the user sees of this.
- **The tunnel state machine owns system DNS**, as in upstream. `set_forwarder` in
  `talpid_core::private_paths` makes the forwarder the system's server in every
  state, and Mullvad's firewall then lets only Krtek's marks ask Mullvad's DNS
  servers. Without a forwarder, calls and rules are upstream's.
- **Apps that ask a server directly** are redirected when that server is one that
  a network or Mullvad hands out (`DnsRedirect` in the `SystemPlan`). What still
  points at it from before is refused. Containers are redirected too, others on
  the network are not. A public server is left alone while Mullvad is off.
- **Two tables**: `krtek-private-redirect` sends questions to the forwarder. It belongs to the
  process (`owned_table.rs`), so the kernel removes it when that ends. `krtek-private-dns`
  refuses what was not redirected, and stays after a kill. The kernel can't redirect a
  connection that is older than the table, but marks it all the same, so the mark only counts
  together with the forwarder's address. The redirection leads to a port of its own too, so it also works while
  another program has port 53 on every address. System DNS is then left alone, and what
  that program asks a server of Mullvad or of a network is redirected. That depends on
  knowing the servers of every network, and those of a new one are known a moment later. So
  plain DNS leaves only from addresses in networks whose servers have been read, and into
  known tunnels, containers and virtual machines. All else goes to the forwarder, for about a
  second after a change, or longer if the system's DNS manager does not answer. With split
  DNS on, the status says "Changing" then. None of this applies while the system asks a DNS
  server of the user's own on this machine: its questions to other servers are left alone, or
  they would come back to it. Then an app that asks a network's server by itself is not
  redirected either.
- **On the way through WireGuard, and into the network that is home, queries for listed names stay
  there by their mark.** It has routes of its own to their servers, and the firewall lets
  nothing with it go anywhere else. A server's address is not private: other programs reach
  it as usual, unless it is in a private range. Over a Local rule they go into its
  network like everything else for the rule's range, and end with its permission.
- **A DNS server that the user runs on this machine** goes on answering other names. Apps
  that ask it get the forwarder, except for excluded ones that ask it by themselves.
- **A network's DNS server in a private range** is asked the direct way where the range goes into
  that network. Elsewhere the forwarder may ask it past the range, but only once the servers of this
  network have been read, about a second after a change. Until then it can be the one of the network
  before, and its address belongs to home or to somebody else here. Only a change of the network itself
  counts (`Networks::just_changed`). That somebody has written a DNS file does not: Krtek causes that
  too, whenever the system is to ask it or no longer.
- **What fails during a change is not answered yet.** systemd-resolved would remember the failure for
  ten seconds, and other programs show it. So while the system is brought to a plan, a network has just
  changed, or Mullvad connects or disconnects (`DnsPlan::is_changing`), the forwarder keeps such a
  question and asks again with each new plan and at the end, where the name belongs by then. It waits
  no longer than for a silent server. Listed names have two seconds in all, and others five as soon as
  they are asked again. Without an end, questions to a server that never answers would live on from one
  change to the next, until they take up all places and nobody else gets an answer.
- **On a network whose DNS server is out of reach that way** the forwarder also runs without
  split DNS. That needs one of the user's own ranges, blocked, sent through WireGuard, or
  sent into another network by a Local rule: home and a cafe can have the same range. Apps
  can't reach the cafe's router then, and get no opening for it. The forwarder asks it for
  them, with no listed names. A server with any other private address is asked as always. It comes for
  what lasts, and only goes once apps reach their server without it (`apps_need_forwarder`).
- **The forwarder ends in order.** First the ways are opened that apps take without it. Then nothing new
  is redirected, and nothing refused, in one step: a question in between would be lost. The table of the
  redirection stays until the forwarder has answered those that it has, because the kernel knows by it
  where the answers belong (`DnsRedirect::with_last_answers_only`). At last it closes its connections
  before it gives up their address. Otherwise systemd-resolved would wait five or ten seconds for an
  answer that does not come, and send other questions into the same dead connection.
- **No DNS connection stays open without a way.** The forwarder closes those that wait for a question
  when a change begins, because the client can have the address of a tunnel that is about to go. One that
  an app has opened past the forwarder can't be redirected later. The firewall ends it with a reset
  (`older_dns_connections`): an open TCP connection ignores every other refusal and waits. Other
  connections into a range that closes are refused as before, and hang until their program gives up.
- **After a crash**, and while an update replaces the service, `krtek-names` and its claims stay
  with systemd-resolved: listed names have no answer, and it goes on with all others. While Mullvad
  is on, the link claims every name, so none has an answer then. The link
  is a dummy one, because a tunnel's link loses its carrier and its claims with the process.
  Apps that ask a network's DNS server directly are refused until the service is back, since
  nobody can tell what they ask for. Where something else manages DNS, the service runs
  `krtek-daemon --restore-dns`, which gives the system its own servers back. Where that is
  NetworkManager, it has a connection `mullvad-dns` while Mullvad is on, with Mullvad's servers. Krtek
  finds its own by a fixed UUID (`DNS_CONNECTION_UUID` in `talpid-dbus`): a restart of NetworkManager gives
  each connection another D-Bus path, and Mullvad's own app uses the same name.
- **What a DNS manager was told has to outlive its restart.** systemd-resolved and resolvconf keep it in
  /run. NetworkManager only keeps what is in a connection, and not what was applied to a running device.
  So Mullvad's servers are in `mullvad-dns` too (`keep_dns`). `krtek-names` is no connection of
  Krtek's: NetworkManager forgets the forwarder there, `resolv.conf` names the network's server, and
  questions to that one are redirected.

Listed names over Local need the rule that split DNS names, and the same way in the system.
With "local at home, WireGuard when away", only a rule that does not permit it here moves on
to WireGuard. While the local network is still being opened, the names fail.

In the daemon, `native_paths::split_dns` decides whom the forwarder asks, and
`native_paths::system::forwarder` turns split DNS on and off: first the forwarder and the
redirection, then system DNS, and in the opposite order. The name of the WireGuard server is
looked up past split DNS, because a listed one would need the tunnel that is still to come.

### Problem reports

On Android, Krtek support goes to the shared GitHub issues URL, not the Mullvad
report-upload or email endpoints. `ProblemReportRepository` owns the complete
in-process description for its lifetime. Navigation, ViewModel teardown, local
log deletion, copying and browser launch never clear that description. Drafts
are not persisted across process death.

The report editor requires a nonblank description, then creates an immutable
`SupportIssueExport` for explicit review. The displayed title and complete body
(including the device details) are the browser and clipboard inputs, with no
hidden redaction or shortening. Editing invalidates the review, including a
queued export. Each repository edit has a new draft identity, so returning to
identical text cannot revive a prior review even if flow collection conflates
the intermediate edit. The public-disclosure warning precedes review/export. A complete
prefill above the existing 4096-character URL bound uses a bare new-issue link
and complete-body copy instead. A browser launch cannot attest submission.
Other help entry points use the bare issues link without exporting hidden
device or report data. Logs remain locally collected/viewed/deleted; sharing
them is a separate user action, never an automatic issue attachment.

Extensive management-event logging retains upstream non-Local payload details.
Its immutable logging projection removes Local policy before formatting
Settings, and uses a scoped summary for Local status. Unknown envelope/Settings
bytes are omitted because they can contain unrecognized Local data; subscriber
messages are not modified. This is private on-device diagnostics, not automatic
public disclosure.


On desktop the flow is the same: `createSupportIssue` builds the complete text, the user reviews
it, and the app opens a new issue in the browser or copies the text. The app and the
`krtek-problem-report` command only collect logs locally. Neither can send anything to Mullvad.

### Update checks

Krtek has no update source of its own on any platform. `HAS_UPDATE_SOURCE` in
`mullvad-daemon/src/version/check.rs` keeps the daemon from asking Mullvad's version API, so
Mullvad is never offered as an upgrade and Krtek is never reported as unsupported.


## Talpid part of daemon

### Tunnel state machine

The tunnel state machine is the part of Talpid that coordinates the events for establishing a VPN
connection. It acts upon requests for establishing a secure VPN connection or for disconnecting an
already established connection and returning the system to its initial state. This involves also
using other parts of Talpid to configure the system so that the security policies are applied and
so that the connection works correctly without any further manual configuration necessary.

The tunnel state machine starts in an initial `Disconnected` state. In this state, no changes are
made to the operating system and no security policies are applied. When a request is sent to the
state machine to establish a connection, the state machine will progress first into a `Connecting`
state that will configure the operating system and setup a tunnel with a connection to a VPN server.
Once the configuration is complete and the connection is verified to be working, the state machine
then proceeds to a `Connected` state.

A request can be made to close the VPN connection. Such request will lead the state machine into
a `Disconnecting` state, which will close the connection to the VPN server and restore the operating
system to its original configuration. After the process is complete, the state machine returns to
the `Disconnected` state.

If an error occurs in the `Connecting` or `Connected` states, the state machine may proceed to an
`Error` state. It might reach this state either immediately (when an error occurs in the
`Connecting` state) or after passing through another state to tear down the tunnel (when an error
occurs in the `Connected` state). Either way, in this state the operating system is configured to
block all connections to avoid leaking any data. The objective is to ensure no data leaks from the
tunnel while the user has requested a secure connection, as defined in the [security document].

A high-level overview of the tunnel state machine can be seen in the diagram below:


                    +--------------+   Request to connect    +------------+
      Start ------->| Disconnected +------------------------>| Connecting |
                    +--------------+                         +----+--+--+-+
                        ^                                      ^  |  ^  |
                        |           Will attempt to reconnect  |  |  |  |
                        |   .----------------------------------'  |  |  |
                        |   |                                     |  |  |
                        |   |                   .-----------------'  |  |
                        |   |                   | Unrecoverable      |  |
                        |   |                   |     error          |  |
                        |   |    Request to     V                    |  |
     System is restored |   |    disconnect +-------+                |  | Connection is configured
       to its initial   |   |   .-----------+ Error +----------------'  |       and working
        configuration   |   |   |           +-------+  Request to       |
                        |   |   |               ^       connect         |
                        |   |   |               |                       |
                        |   |   |  .------------'                       |
                        |   |   |  | Unrecoverable                      |
                        |   |   |  |  error while                       |
                        |   |   |  |  in connected                      |
                        |   |   V  |     state                          V
                     +--+---+------+-+                         +-----------+
                     | Disconnecting |<------------------------+ Connected |
                     +---------------+  Request to disconnect  +-----------+
                                          or unrecoverable
                                               error

[security document]: security.md

#### Trying again after an error

The state machine stays in its error state until it is told to connect. On Linux the daemon does that
by itself (`keep_trying`) if the firewall, the system's DNS or the start of the tunnel failed: after 5
seconds, then after pauses that double up to 5 minutes. The pauses begin from the start again after a
connection, a change of the settings or of the network, a click, or when the system wakes up. A try is
the same `Connect` command as a click, so the firewall goes from blocking to connecting in one
transaction and nothing else is opened. Once the user disconnects there is no next try.

If even blocking failed, traffic goes out directly until a try works. So it tries again after any
error: first after one second, and never later than five seconds after the last try, for as long as
it lasts. Such a try starts no tunnel, since the firewall comes first. The log has each line of these
tries once, and again every ten minutes (`logging::repeats`).

In the disconnected state, the state machine says that Lockdown mode blocks because of the setting,
also if the system has refused the firewall. On Linux the daemon therefore asks the one who writes
the table (`SharedOpenings::status`) and only says "locked down" if the table is there. While the
system refuses it, the daemon (`lockdown`) tries again after the same pauses.

#### When the service hangs

On Linux the daemon tells systemd every ten seconds that it still answers (`watchdog`). For that, a
question goes to its main loop, and from there to the state machine as `AllowLan` with the value that
it has already. That changes nothing in any state and is only confirmed. So systemd is told only while
both of them work off what comes in. After a minute without that, systemd kills the service and starts
it again (`WatchdogSec=` in the unit). It is like a crash: what is blocked stays blocked. The log says
after half a minute who doesn't answer.

Work may take long, but not a minute: with 2,048 local ranges it is a few seconds. The lookup of the
hostname of a custom relay is given up after 35 seconds, like one that fails. In a light sleep of
the computer the clock can go on. So systemd-logind waits before each sleep until the daemon has turned
the watchdog off, and after it the minute starts again. An ordinary end takes about one second, and up to
seven with that many ranges. So systemd waits 15 seconds for it (`TimeoutStopSec=`).

`krtek` asks for the state of the tunnel once beside a command that takes longer than three seconds.
Without an answer within twelve more, it says that the service doesn't answer, and names the command
that restarts it.

If the service hangs again after every start, systemd goes on starting it: that takes a minute each time,
and its limit is for five starts within 20 seconds. The block stays all the time. From the third time on,
`krtek` names the two commands that bring the user back online without Krtek.

#### State machine inputs

There are two types of inputs that the tunnel state machine reacts to. The first one is commands sent
to the state machine, and the second is external events that the state machine listens to. Reacting
to any event can result in the state machine transitioning away to a different state.

<img src="diagrams/tsm-connecting-enter.png">





##### Tunnel commands

Besides the two main commands `Connect` and `Disconnect`, there are a few other commands that can be
sent to the tunnel state machine. The following list includes all the commands the tunnel state
machine can receive.

- *Connect*: establish a secure VPN connection
- *Disconnect*: tear down the active VPN connection and return the operating system to its initial
  configuration
- *Allow LAN*: enable or disable local network sharing, changing the security policies for some of
  the states
- *Block when disconnected*: configures whether the state machine should apply the security policy
  for blocking all connections when it's in the `Disconnected` state, effectively requesting the
  system to never allow connections outside the tunnel

##### External events

Depending on the state of the machine, it will also listen for specific external events and act
on them possibly by changing states. All of these events can be considered as tunnel events, but
they happen on different scenarios and because of different causes.

- *Tunnel is Up*: the tunnel monitor notifies that the tunnel is working correctly
- *Tunnel is Down*: the tunnel monitor notifies that the tunnel has disconnected
- *Tunnel monitor stopped*: communication to the tunnel monitor was lost
- *Is offline*: notify the tunnel state machine if the operating system is connected or not to the
  network, so that it can safely wait for connectivity to be restored without endlessly retrying to
  establish the VPN connection. Some care needs to be taken to not get stuck in the offline state
  for too long on [macOS](allow-macos-network-check.md).

#### State machine outputs

Every time the state machine changes state, it will output a `TunnelStateTransition`. This is an
`enum` type representing which state the tunnel state machine has entered and any associated
metadata that might be useful.

- *Disconnected*
- *Connecting*: includes the information of the endpoint it is trying to connect to
- *Connected*: includes the information of the endpoint it is connected to
- *Disconnecting*: includes the state it will transition to once successfully disconnected, which
  is represented as the action it will take after disconnected, listed below:
  - *Nothing*: proceed to the `Disconnected` state
  - *Block*: proceed to the `Error` state
  - *Reconnect*: proceed to the `Connecting` state
- *Error*: includes the cause of the error and the information if the operating system was
  successfully configured to block all connections

### System DNS management

### Firewall integration

On Linux every change to the firewall goes through `krtek-netfilter`. The kernel only takes a
transaction that arrives in one datagram, and it answers each rule before the first answer can be
read. So this crate joins the transaction into one piece and makes room for it and for all answers. A
change that is too large for that is refused before anything is sent.

If the kernel refuses a policy with the local ranges in it, the same policy is sent without them:
their ranges are closed then, and everything else is blocked as Mullvad wants it. If it refuses that
too, the table from before stays, or none if there was none. Each of Mullvad's tables blocks the
internet outside the tunnel, also the one of a connection that has ended. Whether it is still the same
table is told by its number, since another program may have replaced it.

**Whose table it is.** Since Linux 6.9 a table can belong to a socket and still outlive it
(`Life::Owned`, the flags `owner` and `persist`). Then nobody else can change or remove it while the
service runs: `nft flush ruleset` skips it, and `nft delete table inet krtek` is "not permitted".
Mullvad's table and `krtek-private` with its DNS table are written that way (`Owner`). When the
service is killed, only the owner is gone. The table blocks as before, and the next service takes it
over in one transaction. The kernel refuses to replace such a table with messages that have the flags
field, even if it is empty, so `remove_table` sends one without. Versions of Krtek before this can't
do that. So the block of the startup is written without flags, and the service writes its tables once
more without them as the last thing before it ends (`let_go`).

If the network stays blocked after going back to an older version of Krtek, the service was killed
before that. Restart the computer, or delete the tables. It is no error if one of them is not there:

    sudo nft delete table inet krtek
    sudo nft delete table inet krtek-private
    sudo nft delete table inet krtek-private-dns

**Older kernels** refuse the flags, which Krtek finds out once with a table that it removes in the same
transaction. There the `Watcher` tells when another program has changed Mullvad's table, and it is
written again at once (`kept.rs`), at most ten times a second if two programs undo each other. For a
moment nothing is blocked: 12 to 45 ms in a VM.

**If the table can't be written,** the tunnel state doesn't say so, since Mullvad's state machine
knows nothing of it. `LocalNetworkStatus.mullvad_table` does, in every state: `REFUSED`, or
`OWNED_BY_ANOTHER` if another program has taken the name for itself. Krtek doesn't fight over that one.
It tries its own change every five seconds, and the kernel accepts it as soon as the other one is gone.

### Connection logic

#### Quantum-resistant tunnels

To establish a quantum-resistant tunnel, a pre-shared key (PSK) is derived using a quantum-safe
key encapsulation mechanism (KEM) with the relay. This is achieved by initiating a regular
WireGuard tunnel to the relay and deriving the PSK within the tunnel.
The PSK is stored in memory on the relay and the client, along with a new client generated ephemeral
WireGuard key. Subsequently, a new tunnel is created using the new WireGuard key and the PSK,
ensuring that the tunnel is quantum-resistant.
See the [protocol definition file](../talpid-tunnel-config-client/proto/ephemeralpeer.proto) for
more details on the protocol.

#### Quantum-resistant tunnels & Multihop

To create a multihop tunnel where both hops are quantum resistant the client must negotiate a unique
PSK with both the entry and the exit relay separately. It must use the same ephemeral WireGuard key
on both relays since the end result (just as with regular multihop tunnels) is two peers on a
single WireGuard interface, which can only have a single key for the local peer.

The PSKs are established by first creating a regular multihop tunnel to the exit via the entry relay
and negotiate a PSK with the exit. Then establish a regular tunnel to just the entry and negotiate a
PSK with it. Lastly the client can set up a multihop tunnel using the new ephemeral WireGuard key
and the two PSKs via the entry to the exit.

### Detecting device offline

The tunnel state machine has an offline monitor that tries to detect when a device will certainly
not be able to connect to a tunnel or reach the API. In doing so, the offline monitor cannot send
any traffic. In general, this involves either relying on platform APIs specifically designed for
this purpose or querying the system's networking config to enumerate network interface state or the
routing table.

#### Windows

On Windows, connectivity is inferred if there is a default route and the machine is not suspended.
The suspend/wakeup events matter because tunnel device drivers might not work correctly early after
wakeup. As such, the offline mode is used to enforce a grace period.

The conditions are affirmed by doing the following:
- Listening for changes to the default route, primarily via [`NotifyRouteChange2`] - receiving
  callbacks whenever a default route is changed or added via winnet.
- Checking if the machine is suspended by listening for power state broadcasts by creating a window
  and listening for power state messages.

#### Linux

On Linux, connectivity is inferred by checking if there exists a route to a public IP address.
Currently the Mullvad API IP is used, but the actual IP does not matter as long as it's not a local
one. This is done via Netlink and the route is queried via the exclusion firewall mark - otherwise,
when a tunnel is connected, the address would always be routable as it'd be routed through the
tunnel interface. As such, the offline monitor is somewhat coupled to routing and split tunnelling
on Linux.

NetworkManager sets a new network's route up to 0.2 s before its address. What is sent in between gets
the address of any other link, so nothing comes back, and a handshake is only repeated seconds later.
So in Krtek a new network only counts once the kernel would send from an address of the route's own
interface, or after two seconds: links such as modems can borrow an address for good. The WireGuard
tunnel waits in the same way before its first handshake (`source_towards` in `talpid-routing`).

#### macOS

On macOS, the offline monitor detects whether the host is offline by using `SCDynamicStore` to check
if there's any active network service.

##### Issues

After coming back from sleep, the network reachability callback won't be invoked until macOS has
done some verification tasks, some of which may depend on DNS. Since our firewall will block DNS,
the tasks will be delayed, and so will the callback. Circumventing the call back is of no use -
until the timeouts are hit, macOS won't publish a default route to the routing table, which is
needed for routing tunnel traffic.

#### Android

To detect connectivity on Android, the app relies on [`ConnectivityManager`] by listening for
changes to the availability of non-VPN networks that provide internet connectivity. Connectivity
is inferred if such a network exists.

#### iOS

The iOS app uses WireGuard kit's offline detection, which in turn uses [`NWPathMonitor`] to listen
for changes to the route table and assumes connectivity if a default route exists.

### Split tunneling

See the [split tunneling documentation](split-tunneling.md).

## Frontends

### Desktop Electron app

#### Installing next to Mullvad VPN

On desktop, everything that gets installed has its own name, so Krtek and Mullvad VPN share no
files:

| What | Krtek |
| --- | --- |
| App ID, desktop entry, icon, window | `io.github.alexindigo.krtek` |
| App | `/opt/Krtek` |
| Commands | `krtek`, `krtek-daemon`, `krtek-exclude`, `krtek-problem-report` |
| Services | `krtek-daemon.service`, `krtek-early-boot-blocking.service`, `krtek-network-manager.service` |
| Settings, cache, logs | `/etc/krtek`, `/var/cache/krtek`, `/var/log/krtek`, `~/.config/Krtek` |
| Management socket | `/var/run/krtek` |
| Backup of a static `resolv.conf` | `/etc/resolv.conf.krtekbackup` |

The crates and the cargo binaries keep their upstream names. `build.sh` renames the binaries when it
collects them. Installed programs read environment variables that begin with `KRTEK_`. Those with
`MULLVAD_` are only for building, except for one that Android's app sets itself.

On Linux, the names in the kernel are Krtek's own, too. Tests hold them against those of Mullvad VPN,
which could come back with a merge from upstream:

| What | Krtek | Mullvad VPN |
| --- | --- | --- |
| Interface of the tunnel to Mullvad | `krtek-mullvad` | `wg0-mullvad` |
| Its routing table and firewall mark | `0x306b`, with `0x3068` to `0x306a` beside it for others that do not go into it | `0x6d6f6c65` |
| Connection mark of excluded apps | `0x306c` | `0xf41` |
| Group of excluded apps, `net_cls` class | `krtek-exclusions`, `0x6b7274` | `mullvad-exclusions`, `0x4d9f41` |
| Records in resolvconf | `*.krtek` | `*.mullvad` |

The names of the private paths are in `krtek-native-paths/src/names.rs`.

So on Linux the two run beside each other as any two VPNs do, and neither knows of the other. Krtek
does not look for the Mullvad VPN app and has no special case for it. One of them can be connected to
Mullvad at a time: each has a kill switch, which refuses everything that does not go through its own
tunnel.

Krtek's firewall rules are in nftables tables of its own. `krtek-setup reset-firewall`, and with it the
removal of the package, only removes those. Traffic has to be allowed by the tables of both apps. Either
app can leave its rules in place when it stops, for example in Lockdown mode, and then the other one
stays offline too. Nothing leaks, and only the app that they belong to can remove them. For Krtek's
that is its Lockdown mode, or `sudo /opt/Krtek/resources/krtek-setup reset-firewall`.

NetworkManager would list the tunnels as connections of the user, and "Disconnect" in a desktop's network
menu would take away their addresses and routes, which the service doesn't notice. So the packages bring
`/usr/lib/NetworkManager/conf.d/krtek.conf`, which makes it ignore `krtek-mullvad` and `krtek-wg*`, and
have it read its settings again. `/usr/lib/systemd/network/00-krtek.network` does the same for
systemd-networkd, where a file of the user for every name would have that effect.

What network menus show instead are VPN entries without an interface, one for each of Krtek's connections.
`krtek-network-manager.service` makes them. [Krtek in the menus of NetworkManager](network-manager.md)
says what they mean and how it works.

On macOS, Krtek's rules are in their own `pf` anchor, `krtek`, and removing Krtek leaves the rules in
Mullvad's anchor `mullvad` alone. Apart from that, running next to Mullvad is **unfinished and
untested** there. Two anchors do not add up like two nftables tables:

- `pf` stops at the first matching `quick` rule. The rules of both apps are `quick`, and end with one
  that blocks everything else. So only the anchor which comes first in the main ruleset decides, and
  the other one has no effect. A new anchor is added after the existing ones, so the app which was
  first to set rules wins, until it removes its anchor.
- Traffic which Mullvad would block can therefore get out, if Krtek's anchor comes first and allows
  it, and the other way around. Lockdown mode of the second app does not protect.
- Turning `pf` on and off, and its connection states, are shared. If `pf` was off when Krtek first
  set rules, Krtek turns it off again when it removes them, also if Mullvad needs it by then. Krtek
  also drops connection states that do not fit its own rules, including Mullvad's.

On Windows, these are still the same as Mullvad VPN's, so the two can't run at the same time there:

- The network adapters: names `Mullvad` and `Mullvad GotaTun`, type `Mullvad`, and their identifiers
  (`talpid-wireguard/src/wireguard_nt/mod.rs`, `talpid-tunnel/src/tun_provider/windows.rs`).
- The driver for split tunneling: service `mullvad-split-tunnel` and device `MULLVADSPLITTUNNEL`
  (`talpid-core/src/split_tunnel/windows`, `mullvad-setup/src/driver_setup/split_tunnel.rs`).
- The names and identifiers in the firewall (`windows/winfw/src/winfw/mullvadguids.cpp`,
  `mullvadobjects.cpp`).

On macOS, the service, the anchor and the files have names of Krtek's own, and the system numbers the
interfaces.

### Android

Krtek's logical Android identity uses the fixed private IPv4 address `172.27.1.1/32`
and RFC 4193 ULA `fdf0:ce4a:801d::172:27:1:1/128`. Actual capture families and MTU
follow Mullvad's upstream effective configuration, with the enabled Local and
selected Home route/family union added afterward. If either path needs a family
absent from Mullvad, capture adds the fixed address and default route for that
family. Only eligible Local or Home traffic can leave in that family; other
traffic is blocked, including selected Home while disabled or unavailable. For
an IPv4-only target below 1280, IPv6 needs a capture-only MTU floor of 1280; the
target/carrier MTU is unchanged. Partial capture uses MTU 1280 and private CIDRs. With split DNS enabled,
Android 10+ adds the non-VPN default resolver list and its exact host routes.
With DNS enabled and Android lockdown on, Partial instead captures both default
routes so Android's normal lookup can see both exposed interface families.
Capture-owned OS observation reconciles lockdown changes through normal profile
handover. The caller-scoped OS getter is resampled after every successful Builder
establishment: its pre-establish false is not a lasting lockdown observation.
If either settings observer registration fails, capture observation keeps
blocking DNS coverage through callbacks and establishment until both register.
This does not grant physical or Ordinary authority. Non-Local/non-DNS
traffic is dropped, and each Ordinary DNS I/O retains its live OS gate.
Without DNS demand or lockdown, Partial retains host routes only.
Android 9 retains the DNS-free Partial profile for both Home DNS path choices. The
upstream safe blocking MTU is separately 1380. These app-facing address values
are independent of Mullvad login, key rotation and tunnel assignment.
Tunnel targets translate to their own assigned addresses; Local uses protected,
physical-network-bound sockets. Private networks can still collide with this
fixed pair; private-use addressing does not guarantee collision-free routing.

`Excluded apps skip local rules` defaults to ON, including absent old disk/wire
fields; explicit OFF is retained. It belongs to the canonical Local policy and
its whole-policy compare-and-set token, not a separate preference store. ON
projects Mullvad's effective exclusions into Partial capture. OFF includes those
apps in Partial only, including the retained Partial before target parameters
exist. Full Connecting/Connected, safe blocking and Error retain Mullvad's
exclusions. Disabled split tunneling contributes no exclusions even when names
remain stored. This preference applies to Local- and Home-driven Partial capture
alike. It does not itself create capture or request a tunnel reconnect.

Home is a separate WireGuard target. Its default transport uses a protected,
physical-network-bound UDP socket. "Route through Mullvad" instead sends outer
UDP and endpoint DNS through the exact Mullvad attempt admitted by the Connected
state. Without that admission, Home waits and never falls back to Direct.
One permission covers each outer datagram up to its hand-over to Mullvad's device.
Retiring either the Home or the Mullvad attempt revokes it under the broker lock,
so sends in progress and queued datagrams or fragments stop with the attempt.
Only selected non-default peer prefixes can be routed to Home; disabling it or
losing its attempt does not send those ranges to Mullvad or the physical network.
Eligible Local rules still take precedence.
Import reviews public metadata and selected ranges before saving the tunnel off;
imported DNS values do not change split DNS. Split DNS uses direct Local or the
selected Home attempt, never both, and a failed Home lookup does not fall back.

Android can take the interface away at any time. While Mullvad is off, the daemon
owns that loss: revocation and the vanished VPN network are reports of the same
one. It sets the interface up again after a pause that grows with every further
loss or failure, and earlier when something changes that can help. The pause gives
another VPN app that was just approved the time to connect. Another app's VPN is
only ended when the user connects or switches something on. Before every other
set-up the daemon reads whether another VPN is active and whether the permission
exists, without `VpnService.prepare()`, which would claim the VPN. Until the ranges
are held again, the Local status names the reason, also for WireGuard ranges.
An interface that is missing for more than a few seconds counts as well, even if no
error was reported, and also while Mullvad connects or is in its error state. Then
Mullvad alone sets it up; the daemon only reports.

Descriptor MTU and exposed-family configuration belong to the checked sink epoch,
not the immutable logical session. Necessary sink handovers retain eligible Local
connections; old receipts never authorize writes to a successor. Equal effective
Builder fields reuse the observed sink, including redundant/covered Local routes.
Static inventory found 0 demonstrated avoidable replacements. This is a source
finding, not a measured runtime reduction: equal normalized full and Partial
profiles already reuse. Real route, ordered DNS, MTU, family or UID coverage
changes, forced refresh and actual capture-loss recovery still require their
existing replacement paths. Requested package names do not attest applied UID
coverage; no missing-package/shared-UID optimization or atomic handover is implied.
Local updates its IP-device MTU metadata in place, retaining TCP socket state,
physical sockets, grants and queued output. Its protocol-sized ingress scratch
and byte-credited egress arena already fund maximum-sized packet peaks; a change
does not allocate a new session or depend on fresh root credit. Unsupported MTU
configuration returns a typed refusal. A superseded target cannot acquire
readiness, but does not invalidate an exactly observed Local capture epoch.
DNS and LAN subtraction use the upstream projection once; DNS resolvers are not
globally recaptured or reserved from an explicit Local rule. Mullvad's real gateway
and SOCKS exceptions remain reserved.

Partial unlisted DNS uses its own runtime-only system authority, never a Home
grant or a saved Mullvad target. A passive NOT_VPN + INTERNET observation supplies
the resolver list independently of the app default, which can be Krtek's VPN.
Both the system DNS and Local startup inventories match their own passive
requests, including Android's foreground-network requirement. The inventory is
only a fence: candidates require callback data. Startup rechecks remove members
that no longer match; silence alone never authorizes selection or DNS replies.
Prefer the Local observer's unambiguous physical network; otherwise prefer
validated networks, then Wi-Fi/Ethernet, refusing tied candidates. Incomplete
observations do not select a network, and an empty selected resolver list never
falls back to another network. Every query and I/O checks Android's live lockdown
gate; only an allowed query can protect and bind to that network. Revoked
incarnations, changed capture sinks and Partial/full transitions retire old work.
Complete ambiguous selection has separate reply-only authority when live
lockdown is off: UDP and each Ordinary TCP message receive immediate SERVFAIL,
without network I/O. This authority cannot prepare sockets and retains its exact
ambiguity incarnation, OS gate and output guards; lockdown still drops. Missing
or incomplete observation does not grant ambiguity reply authority.
TCP classifies each framed message separately, so blocked Ordinary messages do
not acquire Home authority. Connected UDP passthrough and unprotected TCP
upstreams are unchanged. The system authority uses the same joined-preparation
mechanism and credited message/reply storage, and closes with the capture owner.

For enabled managed Home on Android 10+, the capture owner projects one fixed
DNS endpoint separately from the ordered original resolvers. The original
list remains scoped to the DNS phase and the current observed capture; the
endpoint itself has no routing or physical authority. Managed Partial uses
the same observation gate as full capture, but retains Partial traffic rules.
An exact observed profile can acknowledge a new target request without
replacing the descriptor or the independent Home data admission. Phase edges
retire old DNS scopes even when the descriptor is unchanged. Real changes to
MTU, routes, address families or exclusions still require a new observed epoch.

The daemon's Android DNS adapter has a separate grant from app forwarding. With
Mullvad off, stock default-network I/O requires both an idle service epoch and
no native capture reservation. The service monitor and broker guard hold that
decision through each stock poll. A reservation before service establishment
fails closed until the service allows physical DNS. Native sink retirement does
not grant stock I/O while the service still owns capture. For physical DNS the
adapter uses the passive system DNS authority's exact physical-network token
and protects and binds UDP/TCP before I/O. A prepared socket survives a capture
handover only while that token is still current and the service allows physical
DNS. The service monitor covers validation and each nonblocking poll; rejected
I/O closes the prepared socket without fallback. A stock TCP operation already
submitted to Android is not cancelled when capture appears; new I/O does not
use the retired grant. Secured intent withdraws direct authority; it does not
admit upstream I/O until the tunnel is Connected and the resolver cache matches
Android's live VPN default. The secured grant retains that network and service
epoch. A resolution carries its grant into HTTPS connection setup and the HTTP
connection task, so neither retries nor a cached connection can use a retired
route. GeoIP prepares the unconnected TCP descriptor on that grant's exact
kernel interface before connect; netd VPN network selection alone can still
fall through. Managed Disconnected uses the authorized protected physical
network. Stable Secured selects the observed VPN interface without bypass.
Revoking target or route authority retires pending and cached connections even
if the socket is not ready. The interface pin also constrains autonomous TCP
retries while cancellation propagates. A failed pin never retries unbound.

Managed selection and current Local routes are initialized before tunnel startup.
Normal Connect/Reconnect commands go directly to the upstream tunnel state machine;
they neither pause target admission nor wait for a blocking capture. A pending
target request owns capture configuration/readiness. Explicit Disconnect and
shutdown still revoke Mullvad admission, with exact-request cleanup and joined
descriptor release; eligible Local sessions remain independent.
Changing Android UID coverage can destroy open sockets, including when the new
preference changes a live Partial or OFF makes full/Partial coverage differ.
Local session retention does not override that platform behavior.
Android system Connect follows the same upstream keyguard and command order even
while a Partial, full or failed capture is retained. Managed capture demand owns
one Android self-binding before the first Builder operation, until demand ends
and descriptor and callback cleanup joins. It survives an Android VPN agent
rebind and gaps between capture generations. This binding neither starts nor
dispatches Connect; stock service lifetime is unchanged without capture demand.
Service teardown permanently closes Builder admission before joining the daemon;
exact descriptor and callback releases remain callable.

Local status is auxiliary to the original management subscription. Its initial
RPC or a malformed Local event can make Local unavailable without cancelling
tunnel, account, relay or ordinary settings updates. A subscription-scoped
revision watermark also covers malformed samples. Samples retain their exact
subscription generation, including a reply completing after stop/start, so a late
initial result cannot replace a newer event; the next valid sample can recover Local status.
Status decoding runs outside the acceptance lock. Subscription/generation/revision
admission and revision/sample commit then form one atomic step, so a rejected
response cannot leave a watermark or suppress a failed current read's fallback.
The fallback checks for a committed sample, not a partially admitted revision.
The initial Local fetch owns convergence when editor generations move during an
RPC: obsolete success and failure results trigger a read for the new generation,
not a fixed retry count or a wait for a later event. Cancellation or a replaced
subscription ends that fetch owner. A stable read retains normal revision
ordering, including a newer event already accepted while the RPC was pending.
Editor demand has its own generation. Its service owner acknowledges the minimum
usable watcher snapshot sequence after applying demand, and Local status carries
that existing source sequence (zero means no identity). Shared management projects
Wi-Fi as Pending until the acknowledged fence is met. A late pre-stop sample
cannot fill a reopened draft just because its publication revision is newer.
Continuous policy observation can acknowledge the already-live sample without
waiting for a new event; fresh same-SSID observations remain observable. The
editor's five-second explanation deadline does not cancel its pending request.
Policy reads retain exact representable values and their validation result.
Unrepresentable Local protobufs stay at the management conversion boundary and
are exposed as a Local read error, never as an OFF/empty replacement. A damaged
rule, tunnel or split DNS entry is off by itself (`rule_fault`, `tunnel_fault`); its
ranges stay blocked if they can be read. `validate_replacement` lets a replacement
keep such an entry as it is, or turn it off, so that everything else can be changed.
A new fault is refused, and so is turning a damaged entry on. When the user deletes
a rule and another one loses its fault by that, for example the 65th, that one works
as the user configured it. The expected
snapshot is an exact comparison token, including representable invalid policy,
so a valid replacement can repair it without changing unrelated settings.
The exclusion preference participates in that token: a legacy expected policy
with an absent field means ON and conflicts with current OFF. Omitting the whole
expected token retains the existing unconditional update semantics.
A save that fails names its reason as one word in the details of the gRPC status:
`not_saved_disk_full`, `not_saved_disk_not_writable` or `range_used_twice`. The codes
are the same as without it.
Unrepresentable reads remain unavailable. Upstream disk loading, defaults and
malformed-file recovery are unchanged.

The daemon owns policy observation demand through the Local registration, not
through cached management settings. The editor contributes a separate demand
lease. The Local bridge registration outlives its observation demand. Enabled
conditional Home policy keeps observation active even without Local rules.
Without policy or editor demand there are no Local source subscriptions or
Wi-Fi identity reads. Policy or editor demand starts fresh observation; the
last demand revokes published physical authority before stopping its source.
Old callbacks and samples cannot restore it. Capture observation and the
upstream default-network listener retain their independent lifetimes; Local
feed events do not grant Mullvad retry intent. Default CLI status/listen fetches
and prints Local only for a configured policy, or an explicit `status local`
request. Disabled configured rules remain visible; JSON/debug output retains
its existing valid-settings representation.

Physical observation has two publication responsibilities. Under its event lock,
the watcher hands a monotone, revocation-only witness to the same Rust authority
before coalescing callbacks into a complete status sample. The shared eligibility
evaluator retires affected receive scopes immediately; harmless refreshes retain
eligible scopes. A change in the matching transport lease retires its incarnation
even if the receive scope stays eligible. A witness cannot admit new work, replace
status, prepare a socket or call the platform. Its revision fences late complete samples and stale
callbacks. New work waits for a complete sample at the current fence. UDP already
held for a stale preparation can wait for confirmation without resetting its scope,
single retry or deadline. JNI witness
conversion failure closes authority immediately; platform demand cleanup is
deferred to the async owner outside the event lock. Committed settings publish
their exact Local policy to that same authority before asynchronous listeners or
payload-free settings events can reread a successor. OFF/ON and loss/return cannot
revive retired Local or Home DNS work. Capture configuration and semantic status
still reconcile asynchronously, without a second eligibility evaluator.

Native WireGuard setup stays in its caller's future and retains upstream pinger
construction and Drop timing. Managed setup instead cancels the exact request,
interrupts pending receipt and PQ/DAITA network waits, and joins device/platform
work already started before releasing its owner. Its private IPv4 probe source
is optional: an assignment without IPv4 still supports ordinary IPv6, while a
private send truthfully reports address unavailable. Peer statistics, not private
probe replies, continue to determine connectivity.

The exact attached carrier admits ordinary traffic when GotaTun starts, before
connectivity and obfuscator commitment publish Up. Before carrier start, the
request owns the same bounded outbound bridge that the carrier will consume.
Ordinary ingress is retained there without blocking later Local ingress while
capacity remains. A full bridge retains one already-read exact selection and
stops further descriptor reads, while control, cleanup and available output keep
running. No requested carrier means ordinary traffic stays blocked.

Both bridge directions keep their 256-item bounds. Already-owned return data
waits for queue capacity or exact retirement, with dequeue/close notifications
registered before the locked capacity recheck. Capture owns its credited read
scratch independently of Local. The Local receiver is constructed only on actual
Local ingress and retained across compatible sink changes. Ordinary data never
enters its parser or flow accounting. Unique owned backing moves to native
handoff; retained views require a separately credited copy. Native allocations
after handoff are outside the shared 64 MiB root and region proof.

Managed daemon shutdown closes admission and joins the TSM through its own
completion signal, not public tunnel events or physical-network updates. Local
socket preparations and sole-fd cleanup then join before platform release. A
failed release returns a failure that retains the daemon and exact recovery
record. JNI keeps the runtime and registrations reachable. Initialization retries
only retained failed cleanup before replacement and refuses a live daemon or a
failed retry; successful cleanup
continues through upstream finalization order.

Capture admission and classification select Local, a tunnel target or Drop.
Tunnel targets translate each received packet or fragment immediately, using
address checksum deltas; they do not reassemble, remember fragment identities
or normalize atomic IPv6 headers. Each input produces one owned packet with
the same length and layout, apart from address/checksum/quotation rewrites.
Transmit MTU is native carrier metadata, not an endpoint receive limit: even
larger incoming fragments are injected unchanged. The adapter neither fragments
IP nor generates PMTU errors; real peer/network ICMP and its quotations pass
through translation. Packets retain the exact target attempt through the final
writer. The assigned source filter and separate private-control path remain
unchanged.

The Home DNS transport uses the Home tunnel's plaintext side. A bounded port
ledger survives carrier replacements and DNS reconfiguration, even when Home DNS
is disabled. For UDP/53, app flows that collide with the configured resolver's
private range or an owned wire port get a distinct alias. Other app flows keep
their ports. A recent direct wire tuple cannot be allocated as an alias or private
port for 30 seconds after its last send. App aliases expire 30 seconds after their
last send; retired private reservations remain quarantined for 30 seconds. Only
exhaustion drops a colliding app flow, with a rate-limited warning. Replies and
ICMP quotations undo app aliases before app address translation. Fragments
without enough information to prove ownership must not cross the private/app
boundary. DNS retains the selected input, attempt and capture sink through final
output; an unavailable Home path never falls back to Local or Mullvad.
Every listed UDP query and every listed message on a TCP connection has a
two-second upstream deadline, even while the Home attempt looks live. A UDP
retry over TCP shares the query's original deadline. Expiry cancels the exchange
and returns SERVFAIL if the input and capture are still current; late upstream
replies cannot replace it. Ordinary DNS deadlines are unchanged.

Translation discovers address and checksum locations once, without validating
endpoint-owned checksums, flags, ICMP codes or complete TCP options. Native
trailing bytes are retained. IPv4 checksum-bearing later fragments use their
wire offsets; IPv6 tails stay opaque after the Fragment header. Real ICMP quotes
are walked iteratively, rewriting matching endpoints only and propagating word
deltas through enclosing checksums. Quotation-description allocations retain
byte credit. Unique owned packet backing is rewritten without a second copy;
retained immutable views require a separately credited copy and last-owner refund.

Source routes, Home Address options and RH0/RH2/SRH final destinations use their
present pseudo-endpoint fields. A changed AH endpoint cannot be authenticated
without its key. An unknown active routing format, an absent required pseudo-
endpoint or an incomplete required checksum word cannot be translated safely.
These are swap limitations, not protocol admission policy: no-swap packets pass.
Opaque/experimental payloads are not a promise to repair unspecified address-
dependent formats. ESP remains opaque: tunnel mode is supported, encrypted
transport-mode pseudoheaders cannot be repaired without the SA. Invalid IPv6
UDP zero checksums remain zero for the endpoint to reject.

Local is a receiver, not tunnel transit. Pristine pinned lwIP 2.2.1 owns canonical
IPv4/IPv6 receive reassembly and UDP reply fragmentation. The daemon's irreversibly
revocable receive scope contains no ports or transport authority. Every retained
input node carries its logical handle and scope; a completed chain must have one
live owner throughout. Only a complete Rust-validated TCP/UDP segment can authorize
a flow and prepare a protected, physical-network-bound socket. smoltcp retains TCP
sequence/MSS/retransmission ownership; kernel sockets retain physical-side IP
processing. Ordinary tunnel classification, stateless fragment translation and
protocol-sized receive scratch are unchanged.

Local's minimal-header UDP payload ceiling is 65507 bytes for IPv4 and 65487 for
IPv6, not IPv6's 65527-byte protocol maximum. Stock lwIP's 16-bit complete-packet
representation includes the base IP header. Accepted additional header bytes
consume their actual space; larger Local input/replies receive typed oversized
refusal, never truncation or fallback. Fragmented IPv4 options, IPv6
extension-prefixed transport and atomic Fragment input remain unsupported.

One process-global native mutex, monotonic clock and 12 MiB reservation cover all
logical handles. Retirement invalidates a handle immediately but retains scope
guards and funding while tagged input nodes remain; stock idle timers reclaim
them. A core-owned condition-variable worker drives timers independently of
Tokio/runtime replacement, joins before replacement and exits on quiescence. A
late wake catches up the bounded stock reassembly horizon before advancing to
the current clock; ingress first ticks older work before admitting a new node.
Quiescent reopen rebases public lwIP timeouts without resetting process time or
reviving receive state. A failed core refuses new work on every logical handle,
while retirement and reference inspection remain available. Its
bounded stack and bookkeeping are included in the same reservation. Native
callbacks borrow synchronously, never authorize or wait for sockets or TUN, and
unowned control output is suppressed. Rust copies and reply storage retain
separate Local credit; this is not a process RSS or kernel-memory bound.

Each physical UDP reply is received whole into protocol-sized scratch only after
reserving a 192 KiB packed output batch. Admission leaves both existing maximum
TCP producer peaks available in the
same reply arena. Idle UDP sockets do not allocate batches. A queued batch also
retains its exact physical-socket incarnation, not just an endpoint receive scope.
It occupies one existing output job, not a queue entry per fragment, including
the 1365-packet maximum IPv4 reply at
MTU 68. Callback capture failure discards the batch before any emission, even
when lwIP returns success. Every packet/retry retains its flow, receive scope and
grant and passes the exact current sink/MTU check. EAGAIN retains the same packet;
successful writes yield between packets. An MTU shrink cancels a remainder
containing obsolete oversized UDP packets without replaying the message. An
already fitting tail stays eligible. TCP state and retransmission ownership
survive compatible handovers.

Reassembly retains stock five-entry and 2048-pbuf per-family pressure/oldest
eviction behavior and first-arrival 15-second IPv4 / 60-second IPv6 countdowns
(reclamation occurs on stock timer ticks, not an exact sub-tick deadline).
Duplicate/overlap refusal can retain earlier pieces; IPv4's key omits protocol,
IPv6 tail-first Next Header can misclassify completion, and fragment IDs can wrap.
These are inherited limitations, not complete RFC corner-case compliance. See
[known issues](known-issues.md). Dependency updates replace the pristine pin and
rerun native/ABI, maximum-length, provenance and complete-consumer gates; a larger
IPv6 ceiling requires a dependency/API decision, not larger pools.

#### Home tunnel settings

The Android Home editor accepts pasted text, a selected WireGuard configuration
file, manual input, or a QR code. Only selecting Scan requests camera permission;
denial does not start an import. The scan pane binds CameraX preview and analysis
to the screen lifecycle. ZXing decodes QR frames on-device, and the pane delivers
one result to the same request-scoped preview path as paste. Leaving the pane
unbinds the camera; cancellation or a replacement request invalidates late results.
The scanner does not save frames or put decoded credentials in saved UI state.

The daemon owns import parsing and the draft. The editor shows redacted preview
metadata and lets the user select specific routes, never default routes. Confirm
is explicit and does not enable the tunnel. The draft survives other changes of the
settings: it is checked against the settings as they are when it is confirmed. If the
tunnel itself was changed or replaced meanwhile, or split DNS while the import sets it,
the first confirmation is refused with `ABORTED` and the next one replaces that change.
The draft and its keys are wiped when it is confirmed, cancelled or ten minutes old.
Switch, route edit and deletion use
the exact displayed policy for compare-and-set; Android waits for persisted
readback. Deletion refuses an enabled split DNS policy that selects the tunnel.
The daemon revokes admission when it publishes the removal and retires the
profile's sealed credentials through its restart-recoverable deletion journal.

An import can also be AmneziaWG, versions 1.0 to 3.1. Its parameters are saved with
the tunnel as text, and its header protection key is sealed with the other keys. If
either cannot be read, or they do not match, the tunnel does not start. It never falls
back to plain WireGuard. Only another import can change these settings. A policy with
parameters that cannot be read is saved only if they are the ones already saved and it
does not turn the tunnel on. So a damaged tunnel can be turned off, deleted or left,
without blocking other changes. The parameters are checked whenever a policy is loaded or
saved. If they cannot be used, the status asks for another import, whether the tunnel is
on or off, and the app does not let the user turn it on. The sealed keys are only checked
when the tunnel starts.

The input can also be a `vpn://` link from Amnezia, for AmneziaWG or WireGuard. A link
only gives the daemon the text of a client configuration, an MTU for a text that has
none, and the DNS servers for Amnezia's two placeholders in a DNS line; the same parser
reads it. Links are unpacked within fixed limits. A link that carries access to a server
or a subscription is refused. Its secrets are skipped in the unpacked input, never copied
out of it, and wiped with it. The preview answers with a draft or with a reason, which
names a setting at most, with what is wrong with it (missing, a wrong value or there
twice), and never holds anything from the input.

Amnezia shows a link as a series of QR codes. The Android app collects their parts in
memory, in any order, and only gives the daemon the whole link. The parts are wiped when
the link is complete and when the user leaves the page.

Conditional Home compares the current selected non-VPN network's assigned IPv4
addresses and the permission-scoped Wi-Fi identity for that exact handle. A
condition pause retires the carrier without changing saved enable intent or the
selected routed ranges. The existing independent Local routes and Mullvad
protection keep their own owners.

### iOS

### CLI

[`NotifyRouteChange2`]: https://docs.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-notifyroutechange2
[`SCNetworkReachability`]: https://developer.apple.com/documentation/systemconfiguration/scnetworkreachability-g7d
[`SCDynamicStore`]: https://developer.apple.com/documentation/systemconfiguration/scdynamicstore-gb2
[`ConnectivityManager`]: https://developer.android.com/reference/android/net/ConnectivityManager
[`NWPathMonitor`]: https://developer.apple.com/documentation/network/nwpathmonitor
