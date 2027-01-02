# Linux packages

`build.sh` makes the packages for Debian and Fedora. The one for Arch is made from the Debian
package:

    dist-assets/linux/arch/build.sh dist/Krtek-<version>_amd64.deb dist

## What installing does

| | |
|---|---|
| Debian, Fedora | Krtek's services are enabled and started |
| Arch | They stay off, as usual there. The package and the app show the command that turns them on |

    sudo systemctl enable --now krtek-daemon

It also enables `krtek-early-boot-blocking.service`.

It makes no difference whether another VPN is installed, also not Mullvad's own app. Until something is
set up in Krtek, its running service changes nothing for others: no firewall rule, route, DNS server or
other service.

NetworkManager and systemd-networkd ignore Krtek's tunnels from then on. If they run, they read their settings
again for that, which interrupts no connection. The menus of NetworkManager get
[entries that switch Krtek](network-manager.md) instead.

An update restarts the daemon if it was running, and otherwise leaves the services as they are. Private
ranges stay blocked meanwhile, also when the daemon doesn't answer.

Removing the package takes back Krtek's own firewall rules, routes and DNS settings, and removes the
device from the Mullvad account, but only if the daemon has ever run. Settings and keys stay, except on
Fedora and with `apt purge`.

## Tests

`ci/linux-packages/run.sh` checks all this with a real package in a container with systemd: alone with a
WireGuard server, beside NetworkManager and systemd-networkd, beside another VPN with the default
route, beside the real Mullvad VPN with Lockdown mode, with updates, reboots and removal.
With the real NetworkManager, it ends the entries in every way that isn't a click, and Krtek has to stay on.
With split DNS, it compares which servers are asked with and without Krtek in 20 setups of
systemd-resolved, and looks for listed names at every other server while everything changes under load.
The workflow `linux-packages.yml` builds the packages and runs it for Debian, Fedora and Arch. It needs
root for the container, so run it by hand only on a machine for tests:

    sudo ci/linux-packages/run.sh arch dist/krtek-bin-<version>-1-x86_64.pkg.tar.zst

With an older package as well, it checks the update from that one and going back to it, and nothing else:

    sudo ci/linux-packages/run.sh arch dist/krtek-bin-<version>-1-x86_64.pkg.tar.zst <older package>
