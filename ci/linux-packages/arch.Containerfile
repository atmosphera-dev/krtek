# A system with nothing that Krtek needs.
FROM docker.io/library/archlinux:latest AS bare
# The image leaves out documentation of all packages, which other systems don't.
RUN sed --in-place '/^NoExtract/d' /etc/pacman.conf
RUN pacman --sync --refresh --sysupgrade --noconfirm --needed dbus
RUN useradd --create-home tester

FROM bare
RUN pacman --sync --noconfirm --needed \
    curl diffutils iproute2 iputils networkmanager nftables openssl p11-kit polkit procps-ng python \
    python-dbus python-gobject wireguard-tools
# Only one of the tests uses it.
RUN systemctl mask NetworkManager systemd-udevd systemd-udev-trigger
# Not installed yet: that is a part of the test.
RUN pacman --sync --noconfirm --downloadonly mullvad-vpn-daemon
