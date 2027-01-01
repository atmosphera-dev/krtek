#!/usr/bin/env bash
set -eu

# Left behind by an installation that was not completed.
rm -f /run/krtek-upgrade /run/krtek-daemon-was-running

# Debian says "upgrade", and Fedora how many versions there will be.
if [[ "${1:-}" == "upgrade" || "${1:-}" == "2" ]]; then
    touch /run/krtek-upgrade
fi

if command -v systemctl &> /dev/null && systemctl is-system-running | grep -vq offline &> /dev/null; then
    if systemctl status krtek-daemon &> /dev/null; then
        # So that what is blocked stays blocked during the upgrade. A daemon that can't be asked is
        # killed, because then it doesn't open anything either.
        timeout 10 /opt/Krtek/resources/krtek-setup prepare-restart \
            || systemctl kill --signal=SIGKILL krtek-daemon.service || true
        touch /run/krtek-daemon-was-running
        systemctl stop krtek-daemon.service
        # It ends by itself then, but the files have to wait for that. An older package has none.
        systemctl stop krtek-network-manager.service 2> /dev/null || true
        cp /var/log/krtek/daemon.log /var/log/krtek/old-install-daemon.log \
            || echo "Failed to copy old daemon log"
    fi
fi

rm -f /var/cache/krtek/relays.json
rm -f /var/cache/krtek/api-ip-address.txt
