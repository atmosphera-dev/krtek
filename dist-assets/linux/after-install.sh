#!/usr/bin/env bash
set -eu

chmod u+s "/usr/bin/krtek-exclude"

# An upgrade keeps the services as they were. The first installation turns them on, but not beside
# Mullvad VPN: only one of the two can run, so nothing changes there until the user turns Krtek on.
MULLVAD_UNIT="/usr/lib/systemd/system/mullvad-daemon.service"
UPGRADE_MARKER="/run/krtek-upgrade"
WAS_RUNNING_MARKER="/run/krtek-daemon-was-running"
if [[ -e "$UPGRADE_MARKER" ]]; then
    systemctl daemon-reload
    if [[ -e "$WAS_RUNNING_MARKER" ]]; then
        systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
    fi
elif [[ ! -e "$MULLVAD_UNIT" ]]; then
    systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
    # Later than the start, or the early boot unit, which is enabled as well, would run now.
    systemctl enable "/usr/lib/systemd/system/krtek-daemon.service"
elif ! systemctl is-enabled --quiet krtek-daemon.service; then
    echo "Mullvad VPN is installed, and only one of the two can run, so Krtek is off. To use Krtek:"
    echo "  mullvad lockdown-mode set off"
    echo "  sudo systemctl disable --now mullvad-daemon"
    echo "  sudo systemctl enable --now krtek-daemon"
fi
rm -f "$UPGRADE_MARKER" "$WAS_RUNNING_MARKER"

# Check if the system supports a new-enough AppArmor version.
function supported_apparmor() {
    [[ -e /etc/apparmor.d/abi/4.0 ]]
}

if supported_apparmor; then
    # Install our AppArmor profile and try to reload AppArmor.
    # The AppArmor profile allow Electron sandbox to work.
    # This disables user namespace restrictions.
    echo "Creating apparmor profile"
    cp /opt/Krtek/resources/apparmor_krtek /etc/apparmor.d/krtek
    apparmor_parser -r /etc/apparmor.d/krtek || echo "Failed to reload apparmor profile"
fi
