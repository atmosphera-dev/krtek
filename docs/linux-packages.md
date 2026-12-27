# Linux packages

`build.sh` makes the packages for Debian and Fedora. The one for Arch is made from the Debian
package:

    dist-assets/linux/arch/build.sh dist/Krtek-<version>_amd64.deb dist

## What installing does

| | Alone | Beside Mullvad VPN |
|---|---|---|
| Debian, Fedora | Krtek's services are enabled and started | They stay off |
| Arch | They stay off, as usual there | They stay off |

While they are off, nothing is changed: no firewall rule, route, DNS server or other service. Krtek and
Mullvad VPN can't run at the same time, and only the user decides which one does. The first two
commands are for the case that Mullvad VPN is installed, and need its service to run. The package and
the app show them, too:

    mullvad lockdown-mode set off
    sudo systemctl disable --now mullvad-daemon
    sudo systemctl enable --now krtek-daemon

The last one also enables `krtek-early-boot-blocking.service`.

An update restarts the daemon if it was running, and otherwise leaves the services as they are. Private
ranges stay blocked meanwhile, also when the daemon doesn't answer.

Removing the package takes back Krtek's own firewall rules, routes and DNS settings, and removes the
device from the Mullvad account, but only if the daemon has ever run. Settings and keys stay, except on
Fedora and with `apt purge`.

## Tests

`ci/linux-packages/run.sh` checks all this with a real package in a container with systemd: alone with a
WireGuard server, beside the real Mullvad VPN with Lockdown mode, with updates, reboots and removal.
The workflow `linux-packages.yml` builds the packages and runs it for Debian, Fedora and Arch. It needs
root for the container, so run it by hand only on a machine for tests:

    sudo ci/linux-packages/run.sh arch dist/krtek-bin-<version>-1-x86_64.pkg.tar.zst
