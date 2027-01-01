# Android split DNS

## Implementation status

Split DNS is configured in Settings > VPN settings > Local network sharing, below
the Local rules. Plain UDP/TCP DNS to an advertised resolver is inspected while
Krtek owns capture. With Mullvad off on Android 10+, Partial capture advertises
and captures the passively selected non-VPN network's resolver addresses. Listed
names use the Home path or fail with SERVFAIL. Unlisted queries keep their original bytes
and destination, using a protected socket bound to that underlying network only
when Android's current "Block connections without VPN" setting is off. When it
is on they are dropped, without granting the VPN provider's exemption to apps.
DNS-enabled Partial captures both default routes while lockdown is on so Android's
normal hostname lookup can use its exposed address families. This is still
Partial: no Mullvad carrier or Ordinary forwarding, and non-Local/non-DNS packets
are dropped inside Krtek. Lockdown changes rebuild the profile; open Local
connections may drop during that coverage change. Lockdown off or split DNS
disabled retains host routes only. No resolver-probe address routes are added.
Android 9 cannot expose this current OS gate: split DNS is paused in Partial,
with Android handling DNS as for stock Mullvad. Full capture works on Android 9.

The physical network is the Local observer's unambiguous selection when available.
Otherwise Krtek prefers validated networks, then Wi-Fi/Ethernet. Equal candidates
return immediate SERVFAIL for Ordinary UDP and each TCP message when lockdown is
off, rather than choosing by callback order. With lockdown on they still drop.
Missing or incomplete observation remains unavailable. Observation
is passive: Krtek does not request a new connection or add a network permission.

Krtek's own service lookups (such as GeoIP or API names) are not app split DNS.
With Mullvad off and capture possible, they use only the observed non-VPN
network's resolvers through protected sockets bound to that network. If that
authority or socket preparation fails, there is no default-network fallback.
With no Krtek VPN confirmed, or with Mullvad on, they use the upstream default
resolver path. This does not let unlisted app queries bypass Android lockdown.

## Settings screen

| # | Control | Behavior |
|---|---|---|
| 1 | Use home DNS for listed domains | Saves immediately. Turning it on with an incomplete configuration opens the editor instead; nothing is saved until Save |
| 2 | Summary | Shows where it is used (for example "Used on Wi-Fi: My home"), the home network rule's current status, Home DNS IP, home network and the domains without their final dot |
| 3 | Edit split DNS | One draft for domains, Home DNS IP and home network. Each domain shows the normalized name it matches. Save stores the whole Local policy atomically with the screen's other changes |
| 4 | Home network | Lists the existing Local rules with their network. Choosing one never enables, broadens or otherwise changes that rule |
| 5 | Errors and conflicts | Invalid input names the field to fix and keeps the draft. If the saved split DNS settings changed while editing, the draft stays and a second Save replaces them. Back or Cancel with changes asks before discarding |
| 6 | Invalid saved settings | When only the split DNS part of the stored policy is invalid, the editor stays available to repair it; other Local controls stay locked as before |
| 7 | Private DNS note | Explains that Private DNS and apps' own secure DNS skip split DNS, with a button to Android's network settings. Krtek never changes these settings itself |

## Names and Home DNS

Split DNS chooses a DNS server by the question's domain. It is separate from
app split tunneling and from the IP rules that decide where connections go.

| # | Setting | Meaning |
|---|---|---|
| 1 | Domain | `home`, `.home` and `HOME.` identify the same suffix. It matches `home` and `nas.home`, not `myhome` or `home.example`. Full public domains and valid internationalized names are supported by the policy contract |
| 2 | Home DNS IP | The numeric address of the router or Home DNS server, for example `192.168.1.1`. Krtek's fixed virtual interface addresses are not the Home server |
| 3 | Home network | An existing Local rule covering that server. Saving DNS must not enable the Local master/rule, broaden its addresses or remove its network conditions |
| 4 | Enable | Disabled by default, including old installations without a split-DNS policy. Incomplete disabled configuration can be retained; enabling requires domains, a valid server and a covered rule association |

Entries cover the exact name and its subdomains on DNS label boundaries. Equal
normalized entries deduplicate; overlapping suffixes are harmless. The editor
shows names without the final root dot and previews the normalized identity.
Invalid drafts remain repairable rather than silently disappearing.

Use full names such as `nas.home`: bare `nas` is not expanded. Wildcards, URLs,
paths, port-qualified names and IP literals are not domain entries. Reverse
lookups need the relevant reverse-zone entry. A CNAME, SRV or HTTPS/SVCB target
outside a listed domain does not automatically become Home; a subsequent
question is classified using that target's own name.

## Delivery contract

Listed questions use only the configured Home server under existing live Local
eligibility. If that server cannot be reached, the question fails instead of
trying another resolver. Home negative/error responses do not trigger Ordinary
fallback. Krtek can serve Home only while it owns a usable VPN capture and has
the necessary Local authority; force-stop or VPN permission loss is outside
that promise. Plain UDP/TCP Home DNS is not encrypted by socket protection.
The Home server controls its own recursion and logging.

Unlisted names retain ordinary resolver choice and permission to send: the
admitted Mullvad path, existing private-custom/Local handling or the unsecured
underlying-system path where allowed. Error/OS blocking does not grant a new
physical fallback. If the ordinary resolver was already Home, unlisted names
can still go there. This is not a promise that Home never sees unlisted names.
Advertised endpoints, latency, failure timing and Android network validation
can differ; destination preservation is not packet-for-packet equivalence.

Both UDP and TCP, normal record types, complete messages, TTLs and DNSSEC
material must be preserved. No Krtek answer cache is added. Android and apps
can retain their own cached answers, so policy edits need not change an app's
destination immediately. This forwarder does not claim local DNSSEC validation.

A DNS answer never adds a Local route. Connections still need matching IP
authorization or the ordinary tunnel. A Home answer containing a public IP
does not grant direct internet access. Normal hostname and certificate checks
remain necessary; DNS does not rewrite URLs, SNI or service identity.

## Known limits

- Android Private DNS (DNS over TLS on port 853) and apps' own encrypted DNS
  (DNS over HTTPS, for example Chrome's Secure DNS) do not use the plain DNS
  endpoint, so they skip split DNS. Turn them off to rely on split DNS; Krtek
  must not change them silently. Strict or Automatic Private DNS observations
   are not a compatibility promise. With managed Home, the VPN advertises one
   managed alias instead of the real resolver list. Android Automatic Private
  DNS can no longer select DNS over HTTPS by the real resolver's IP. Krtek
  relays TCP/853 unchanged to an eligible original resolver, without doing
  TLS itself or falling back to plaintext. Android can still send its own
  opportunistic plaintext query, as in stock mode. Strict is unchanged.
  The settings button opens Android's network settings, where Private DNS is
  found; Android has no public direct link.
- Temporary managed-Home limitation: the VPN explicitly routes the selected
  managed alias as a `/32`. When Android replaces its VPN during a lockdown
  toggle, Android's own Automatic Private DNS validator can still send a
  payload-free TCP SYN to the managed alias on port 853 over the physical
  network. This is not Krtek forwarding or permission for a DNS query, TLS
  data, or any other traffic outside the VPN.
- Android 9 pauses split DNS while Mullvad is off; see Implementation status.
- Apps outside Krtek's captured UID range or using hardcoded resolvers are not
  universally confined by this feature.
- Android and apps cache answers, so a policy change need not change an app's
  destination immediately.
- A truncated Home answer is retried over TCP only when the client can reach
  Home over TCP; otherwise the listed question fails.

Existing [Android limitations](known-issues.md), including capture transition
gaps and OS bypasses, remain. This work does not resolve the separate fragmented
public-DNS finding or provide physical-phone/cellular certification.

# Linux split DNS

Turn it on with `krtek split-dns on` or in the app. Listed names go only to your own DNS
server, or have no answer. All other names are looked up as without Krtek. On networks that pause
WireGuard, listed names are looked up as without Krtek, too: see "What to expect".
`krtek split-dns status` says which server is asked now.

## With systemd-resolved

systemd-resolved chooses a DNS server for each name: the one with the closest claim to it,
such as `Domains=~home.example`. If several have the same claim, it asks them all. While
Mullvad is off, Krtek claims your domains and nothing else, so your other settings, VPNs and
`resolved.conf` keep working. Two things follow from the way it chooses.

A server that is asked over port 53 is no problem: Krtek sees each question, and sends those
for your domains to your server. It can't look into questions to a server with encryption
(`DNSOverTLS=`), with a port of its own, or with an address of one link (`fe80::`). Such a
server is **blocked** for systemd-resolved
while it would get names of your domains:

| # | Why | What you can do |
|---|---|---|
| 1 | Another connection or `resolved.conf` has one of your domains, or one below it, as its own | Take the domain away there or from your list |
| 2 | `ResolveUnicastSingleLabel=yes`, and an entry without a dot, such as `nas`, is on your list. systemd-resolved then asks every server for the name `nas` | Turn the setting off, or list a longer name |
| 3 | One of these was true a moment ago, or systemd-resolved had lost Krtek's claims. It goes on with a lookup for up to two minutes | Wait, or `systemctl restart systemd-resolved` |

`krtek split-dns status` names each blocked server with the reason, and the app says why.
Names that only this server knows are not found meanwhile. Other programs that use it,
such as a browser with its own secure DNS, are not concerned.

## What to expect

- **The first lookup at an encrypted server can take a second longer** after a change: when
  split DNS or a VPN is turned on, or systemd-resolved restarts. Krtek holds its first packet
  until it is sure about the claims. systemd-resolved sends data with that packet (TCP Fast
  Open), and Linux only repeats such a packet after a second. Krtek does not turn Fast Open
  off, because that would concern the whole system.
- **On the networks that pause WireGuard**, your domains are looked up as without Krtek, by the DNS
  server that the network hands out. You don't have to set it, and another part of your home can have
  another one. That is also so while WireGuard is off, and with Mullvad on. The server in the settings is
  only asked through WireGuard, when you are away. If the network hands out no private DNS server, such
  as 192.168.1.1, but only public ones, your domains are looked up like all others: by Mullvad while it
  is on.
  Then the settings of systemd-resolved count for them as without Krtek, for example an encrypted
  server for the whole system.
- **For about a second after a change of the network**, names wait for their answer if the new network's
  DNS server has an address in one of your ranges. Until then it can still be the one of the network
  before. Where WireGuard pauses, your domains wait for that server, too.
- **While Krtek's service is not running after a crash**, your domains have no answer, and
  all other lookups through systemd-resolved go on, unless Mullvad was on: then Krtek answers every
  name, and none has an answer. Programs that ask your network's or your
  VPN's DNS server directly are refused, and so is a server on port 53 with a claim to your
  domains. This ends when the service is back, or when you turn split DNS off or remove Krtek.
- **On, and new domains, count from the moment that the status says "On"**, which takes a
  fraction of a second. What was asked before that has been asked already. systemd-resolved goes on
  with such a lookup for up to two minutes, so a server with encryption can get the name a little later.
  What was asked while it was on stays at home also when you turn it off and on again at once. Servers
  with encryption are not asked then until about two seconds after that.
- **At the start of the computer** no name of your domains gets out, either. While Krtek's service
  starts, systemd-resolved can't ask servers with encryption at all, for about two seconds.

## Known limits on Linux

- **A server that systemd-resolved knows already gets one of your domains while everything
  runs.** This needs a server that Krtek can't look into, see above. systemd-resolved uses the
  new claim before anybody hears of it, so names of your domains can go there until Krtek has
  noticed. In the package tests that was up to about 0.1 s after each change to an encrypted
  server, and nothing for one that only has a port of its own. A new connection, a new server and a
  restart of systemd-resolved have no such gap. The same goes for somebody who takes Krtek's
  claim away by hand, with `resolvectl revert krtek-names`. While Krtek's service is dead,
  nobody notices such a change until it is back.
- **A name without a dot, after a setting was deleted without loading that.** Such a name of
  yours can go to a DNS server that Krtek can't look into, if `ResolveUnicastSingleLabel=yes` was
  loaded from the file `/run/systemd/resolved.conf` or the folder `/run/systemd/resolved.conf.d`,
  and that file or whole folder was deleted before Krtek first looked. Nothing tells what
  systemd-resolved has loaded then: the time of `/run/systemd` changes with every startup. It
  ends when systemd-resolved is reloaded or restarted.
- **A program can ask for one connection by name**, as `resolvectl query -i eth0` does. Then
  systemd-resolved leaves out all claims. If Krtek can't look into the questions to that
  connection's DNS server, it gets the name, also one of your domains.
- **systemd-resolved runs, but the system doesn't use it:** `/etc/resolv.conf` is a file of its own
  instead of a link to that of systemd-resolved. Krtek sets that file then, and has no claims in
  systemd-resolved. Programs that ask it all the same, as `resolvectl query` does and on many systems
  every program (`resolve` in `/etc/nsswitch.conf`), get your domains from the servers in
  `resolved.conf`. Make the file a link, or turn systemd-resolved off:
  `ln -sf ../run/systemd/resolve/stub-resolv.conf /etc/resolv.conf`.
- **Another program has port 53 on every address**, which the status says. Then Krtek has no claims,
  either, and a server with encryption in the settings of systemd-resolved gets your domains.
- Programs with their own encrypted DNS skip split DNS, as everywhere.
