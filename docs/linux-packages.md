# Linux packages

There are two kinds with the same name, `krtek` (`krtek-bin` on Arch), and the same service: with the
Qt app of `desktop/qt`, and with the Electron app. The first one replaces the other as an update and
keeps all settings.

## Packages with the Qt app

They are for Debian 13, Fedora 44 and Arch, or later, because the app needs Qt 6.8 and uses the
libraries of the system. They are made in two steps:

    ./build.sh --optimize --service-files
    dist-assets/linux/qt/build.sh dist/krtek-service-files-<version>.tar dist/qt

The first one runs in the build container (see `BuildInstructions.md`) and builds the service, which is
the same everywhere. The second one runs on the distribution that the package is for, with the same
commit checked out, and builds the app. It needs what these two files list:

    desktop/qt/scripts/packages/<debian|fedora|arch>
    dist-assets/linux/qt/<debian|fedora|arch>/build-packages

On Arch it can't run as root.

- A package for Fedora works on the version it was built on and on later ones, also with a newer Qt. For
  that, the QML of the app is compiled to bytecode only (`dist-assets/linux/qt/bytecode.cmake`).
- Libraries that the programs link are found by the tools of the distribution. What Qt loads while the
  app runs is written down by name, in `dist-assets/linux/qt/`.
- The scripts that run while installing and removing are those of `dist-assets/linux/`, without the parts
  between `# Electron only: begin` and `end`.
- After an update from the Electron app, the app deletes its caches in `~/.config/Krtek`.

## Packages with the Electron app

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
ranges stay blocked meanwhile, also when the daemon doesn't answer. If the app is open, it is ended and
not started again.

Removing the package takes back Krtek's own firewall rules, routes and DNS settings, and removes the
device from the Mullvad account, but only if the daemon has ever run. Settings and keys stay, except on
Fedora and with `apt purge`.

## Tests

`ci/linux-packages/run.sh` checks all this with a real package in a container with systemd: alone with a
WireGuard server, beside NetworkManager and systemd-networkd, beside another VPN with the default route,
beside the real Mullvad VPN with Lockdown mode, with updates, reboots and removal. With the real
NetworkManager, it ends the entries in every way that isn't a click, and Krtek has to stay on. Before that,
on a system with nothing that Krtek needs: the package has to bring everything, and the app has to open. With
a package of the Electron app as well, it updates from that one while its app is running. With the program
that `ci/linux-packages/pages.sh` builds, it also opens every page of the app.
`ci/linux-packages/named-by-app.py` finds in the app's code which files, services and programs it starts or
tells the user to run, and those have to be there.

A fault of the service that is understood but not fixed yet is reported as `KNOWN FAULT OF THE SERVICE`.
The checks go on after it, and still fail in the end.

With split DNS, it compares which servers are asked with and without Krtek in 20 setups of
systemd-resolved, and looks for listed names at every other server while everything changes under load.

`ci/linux-packages/lint.sh` compares what `lintian`, `rpmlint` or `namcap` say about both packages.

The workflow `linux-packages.yml` builds the packages and runs all of it for Debian, Fedora and Arch. It
needs root for the containers, so run it by hand only on a machine for tests. The program that opens every
page is built from the build folder of the package, so that one has to stay:

    mkdir -p build/qt-app build/qt-pages
    KRTEK_APP_BUILD=$PWD/build/qt-app dist-assets/linux/qt/build.sh dist/krtek-service-files-<version>.tar dist/qt
    ci/linux-packages/pages.sh build/qt-app build/qt-pages
    sudo ci/linux-packages/run.sh arch dist/qt/krtek-bin-<version>-1-x86_64.pkg.tar.zst \
        dist/krtek-bin-<version>-1-x86_64.pkg.tar.zst build/qt-pages

With `--going-back`, it checks the update from an older package and going back to it, and nothing else:

    sudo ci/linux-packages/run.sh --going-back arch dist/qt/krtek-bin-<version>-1-x86_64.pkg.tar.zst \
        <older package>
