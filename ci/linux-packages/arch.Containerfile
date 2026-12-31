FROM docker.io/library/archlinux:latest
RUN pacman --sync --refresh --sysupgrade --noconfirm --needed \
    alsa-lib curl dbus diffutils gtk3 iproute2 iputils libnotify networkmanager nftables nss openssl p11-kit procps-ng python \
    wireguard-tools
# Only one of the tests uses it.
RUN systemctl mask NetworkManager systemd-udevd systemd-udev-trigger
# Not installed yet: that is a part of the test.
RUN pacman --sync --noconfirm --downloadonly mullvad-vpn-daemon
