# A system with nothing that Krtek needs.
FROM docker.io/library/debian:13 AS bare
RUN apt-get update && apt-get install --yes --no-install-recommends dbus systemd systemd-sysv
RUN useradd --create-home tester

FROM bare
RUN apt-get install --yes --no-install-recommends \
    ca-certificates curl iproute2 iputils-ping libpam-systemd network-manager nftables openssl polkitd \
    procps python3 python3-dbus python3-gi systemd-resolved udev wireguard-tools
# Only one of the tests uses each of them.
RUN systemctl disable systemd-resolved
RUN systemctl mask NetworkManager systemd-udevd systemd-udev-trigger
RUN curl --fail --silent --show-error --location --output /mullvad.deb \
        https://github.com/mullvad/mullvadvpn-app/releases/download/2026.5/MullvadVPN-2026.5_amd64.deb \
    && echo "aa6bd00452588597f50e8ca2f02bb91e9c295c4f01b0ae907354552e7428e7ab  /mullvad.deb" | sha256sum --check
