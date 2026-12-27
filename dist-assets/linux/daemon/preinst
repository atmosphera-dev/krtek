#!/usr/bin/env bash
set -eu

if which systemctl &> /dev/null && systemctl is-system-running | grep -vq offline &> /dev/null; then
    if systemctl status krtek-daemon &> /dev/null; then
        /opt/Krtek/resources/krtek-setup prepare-restart || true
        touch /run/krtek-daemon-was-running
        # The units are enabled again only if they were. Some people start Krtek by hand.
        if ! systemctl is-enabled --quiet krtek-daemon.service; then
            touch /run/krtek-daemon-was-not-enabled
        fi
        systemctl stop krtek-daemon.service
        systemctl disable krtek-daemon.service
        systemctl disable krtek-early-boot-blocking.service || true
        cp /var/log/krtek/daemon.log /var/log/krtek/old-install-daemon.log \
            || echo "Failed to copy old daemon log"
    fi
fi

rm -f /var/cache/krtek/relays.json
rm -f /var/cache/krtek/api-ip-address.txt
