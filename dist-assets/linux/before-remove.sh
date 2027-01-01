#!/usr/bin/env bash
set -eu

echo "Running before-remove.sh"
# SIGTERM for some reason causes the app to crash sometimes and SIGINT works as expected.
pkill -2 -x "krtek-gui" || true
sleep 0.5
pkill -9 -x "krtek-gui" || true

is_number_re='^[0-9]+$'
# Check if we're running during an upgrade step on Fedora
# https://fedoraproject.org/wiki/Packaging:Scriptlets#Syntax
if [[ "$1" =~ $is_number_re ]] && [ "$1" -gt 0 ]; then
    exit 0;
fi

if [[ "$1" == "upgrade" ]]; then
    exit 0;
fi

# the user might've disabled or stopped the service themselves already
systemctl stop krtek-daemon.service || true
# It ends by itself then, but deletes its entries in NetworkManager first.
systemctl stop krtek-network-manager.service || true
systemctl disable krtek-daemon.service || true
systemctl stop krtek-early-boot-blocking.service || true
systemctl disable krtek-early-boot-blocking.service || true

# The daemon creates these when it runs for the first time. Without any of them there is nothing to
# take back.
if [[ -d /etc/krtek || -d /var/log/krtek || -d /var/cache/krtek ]]; then
    /opt/Krtek/resources/krtek-setup reset-firewall || echo "Failed to reset firewall"
    /opt/Krtek/resources/krtek-setup remove-device || echo "Failed to remove device from account"
fi
