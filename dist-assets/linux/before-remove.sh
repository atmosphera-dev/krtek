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

# Mullvad VPN uses the same firewall table. If it is installed, only remove the rules when they
# are known to be Krtek's.
MULLVAD_UNIT="/usr/lib/systemd/system/mullvad-daemon.service"
if systemctl is-active --quiet krtek-daemon.service || [[ ! -e "$MULLVAD_UNIT" ]]; then
    reset_firewall="true"
else
    reset_firewall="false"
fi

# the user might've disabled or stopped the service themselves already
systemctl stop krtek-daemon.service || true
systemctl disable krtek-daemon.service || true
systemctl stop krtek-early-boot-blocking.service || true
systemctl disable krtek-early-boot-blocking.service || true

if [[ "$reset_firewall" == "true" ]]; then
    /opt/Krtek/resources/krtek-setup reset-firewall || echo "Failed to reset firewall"
else
    echo "Leaving the firewall alone, since Mullvad VPN is installed and Krtek was not running"
fi
/opt/Krtek/resources/krtek-setup remove-device || echo "Failed to remove device from account"
