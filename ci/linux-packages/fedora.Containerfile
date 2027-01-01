# A system with nothing that Krtek needs. The oldest Fedora that gets updates, because a package works
# from the version on that it was built on.
FROM registry.fedoraproject.org/fedora:44 AS bare
RUN dnf install --assumeyes --setopt install_weak_deps=False dbus-daemon systemd util-linux
RUN useradd --create-home tester

FROM bare
RUN dnf install --assumeyes --setopt install_weak_deps=False \
    NetworkManager curl diffutils dbus-libs findutils iproute iputils libXScrnSaver libnotify libselinux-utils \
    nftables openssl p11-kit-trust polkit procps-ng python3 python3-dbus python3-gobject-base \
    selinux-policy-targeted setools-console systemd-networkd systemd-pam systemd-resolved systemd-udev \
    wireguard-tools
# Only one of the tests uses each of them.
RUN systemctl disable systemd-resolved
RUN systemctl mask NetworkManager systemd-udevd systemd-udev-trigger
RUN curl --fail --silent --show-error --location --output /mullvad.rpm \
        https://github.com/mullvad/mullvadvpn-app/releases/download/2026.5/MullvadVPN-2026.5_x86_64.rpm \
    && echo "6cd0de1c42527b67870e2991f9c0a0399ed6a565f866476536a4d240b289af74  /mullvad.rpm" | sha256sum --check
