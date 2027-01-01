# Krtek in the menus of NetworkManager

On Linux, every menu that shows the VPNs of NetworkManager shows Krtek, too: one entry for Mullvad, and one for
each tunnel of your own. An entry is a switch and a lamp, and nothing else. NetworkManager gets no
interface, address, route or DNS server from it, and Krtek works the same without it.

| Entry | When it is there |
| --- | --- |
| `Krtek: Mullvad` | While somebody is logged in. Without a login only while Mullvad is on, which blocks the internet then, so that it can be turned off |
| `Krtek: WireGuard`, `Krtek: AmneziaWG`, or the tunnel's name | For each tunnel that is saved in Krtek |

It works with `nmcli` as well:

    nmcli connection up "Krtek: WireGuard"
    nmcli connection down "Krtek: WireGuard"

## What "on" means

**Switched on in Krtek, not that traffic flows.** A tunnel that is paused at home, waits for a network or has
failed is on. So is Mullvad while it connects, or blocks because of an error. `krtek status` and the
app say more.

**"Off" doesn't mean that the internet is open.** With Lockdown mode, Krtek blocks it while Mullvad is off,
and the entry can't show that.

"Disconnect" switches Krtek off, and "Connect" switches it on. After a click, an entry is "connecting" until
Krtek has done it, for at most 15 seconds.

**Krtek only goes off when somebody has pressed "Disconnect".** If an entry ends for any other reason, for example
because the network has changed, the computer sleeps, or NetworkManager restarts or crashes, Krtek stays on and
the entry comes back. The same if nobody can tell why it has ended.

## Good to know

- Without a network, NetworkManager starts no entry. If Krtek is on, the entry follows as soon as there is one.
- The entries stay while Krtek's service restarts. A click then counts if the service is back within ten
  seconds. They go when it is stopped, or doesn't answer for a minute.
- They are only in memory. An entry that is renamed, edited or deleted comes back as it was.
- All users see them. A user in front of the computer may switch them, others need an administrator.
- If `KRTEK_MANAGEMENT_SOCKET_GROUP` limits Krtek to a group, there are no entries.
- A menu that ends all VPNs at once, such as GNOME's large button, ends Krtek's, too. A VPN that is tied to a
  Wi-Fi comes on with that Wi-Fi, and stays on without it.
- While several tunnels can't be switched one by one, "Connect" fails for them, and after "Disconnect" the entry
  comes back.

## In the desktops

Tried with Atmosphera 0.15.9, GNOME 51 and Plasma 6.8. In none of them, Krtek goes off because of a logout,
because the computer sleeps, or because NetworkManager restarts.

| | Atmosphera's VPN menu | GNOME's quick settings and Settings | KDE's applet and System Settings |
| --- | --- | --- | --- |
| Connect | Yes | Yes | **No**, see below |
| Disconnect | Yes | Yes | Yes, in the applet |
| Paused at home | Like connected | Like connected | Like connected |
| Rename | Not there | The old name comes back at once | KDE can't save it |
| Remove | Not there | The entry comes back at once | The entry comes back at once |

- **KDE** only connects kinds of VPNs that it has a plugin for, and there is none for Krtek yet. "Connect" says
  "Plasma is missing support for 'krtek' VPN connections." The app, `krtek` and `nmcli` connect.
- KDE shows "0 B/s", because no traffic goes through an entry.
- GNOME warns that all details will be lost when an entry is removed. The tunnel in Krtek stays as it is, and on.
- GNOME's page about an entry says "unable to load VPN connection editor". There is nothing to edit: the settings
  are in Krtek.

## Turning the entries off

    sudo systemctl mask --now krtek-network-manager

And on again:

    sudo systemctl unmask krtek-network-manager
    sudo systemctl start krtek-network-manager

Krtek itself doesn't notice. Without NetworkManager there are none anyway.

If something is wrong with them: `journalctl --unit krtek-network-manager`. It has a line for each click and for
each entry that has ended without one, but no names of networks or tunnels.

## How it works

`krtek-network-manager.service` runs `krtek network-manager`, a process of its own, so that a fault in it can't
reach the service that holds the firewall and the keys. It is root, because NetworkManager takes VPNs only from
root, but without any capability, without a network, and without access to Krtek's settings and keys.

| File in `mullvad-cli/src/network_manager` | What |
| --- | --- |
| `rules.rs` | All decisions, without a bus or a clock: what an event means for Krtek, and for the entry |
| `bus.rs` | NetworkManager on D-Bus. Each activation has a connection of its own |
| `entries.rs` | Which entries there are, their names, and what is saved in NetworkManager |
| `orders.rs` | Orders to Krtek, one after the other for each connection |

NetworkManager's call "Disconnect" has no reason in it. The signal before it has: state 3 with reason 2 only comes
from somebody who ended exactly this entry. What comes later isn't true any more, since a deleted entry ends with
"the user", too. So signals and calls are read from one stream, in their order, and only the first signal counts.
`disconnect_called` is the one place that can switch Krtek off.

An entry that the program has started itself never switches Krtek on, and neither does one that was there
before the program. Otherwise it could undo what the user has just done in the app.

`krtek-daemon.service` wants the unit, and `StopWhenUnneeded=` ends it with the service. Unlike with `PartOf=`,
it goes on while systemd starts the service again, after a crash as well. The scripts of the packages stop it
explicitly, because they have to wait for that.

The order of signal and call is not written down in NetworkManager, so `ci/linux-packages/network-manager-entries.sh`
tries all this with the newest one of Arch, and with those of Debian and Fedora. If the signal goes away,
"Disconnect" does nothing and Krtek stays on. Only another cause for the same signal would be dangerous: look for
`USER_DISCONNECTED` in its source with each new main version.
