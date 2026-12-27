#!/usr/bin/env bash
# This is to mitigate post-uninstall hooks being ran AFTER post-install hooks
# during an upgrade on Fedora.
set -eu

# With Mullvad VPN installed, Krtek may be off on purpose. See after-install.sh.
if [[ -e /usr/lib/systemd/system/mullvad-daemon.service ]]; then
    exit 0
fi

# Repeated enablement of the daemon service will result in the early-boot unit
# being executed when the daemon is already running, which results in the
# firewall rules being applied.
if ! systemctl is-enabled krtek-daemon && ! systemctl is-active krtek-daemon; then
    systemctl start krtek-daemon.service || true
    systemctl enable "/usr/lib/systemd/system/krtek-daemon.service" || true
fi
