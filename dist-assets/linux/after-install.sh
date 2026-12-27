#!/usr/bin/env bash
set -eu

chmod u+s "/usr/bin/krtek-exclude"

# Only one of Krtek and Mullvad VPN can run. If Mullvad VPN is installed, Krtek's services stay as
# they were before an upgrade, and off after the first installation. Then nothing changes until the
# user turns Krtek on.
MULLVAD_UNIT="/usr/lib/systemd/system/mullvad-daemon.service"
WAS_RUNNING_MARKER="/run/krtek-daemon-was-running"
WAS_NOT_ENABLED_MARKER="/run/krtek-daemon-was-not-enabled"
if [[ ! -e "$MULLVAD_UNIT" || -e "$WAS_RUNNING_MARKER" ]]; then
    systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
    # Later than the start, or the early boot unit, which is enabled as well, would run now.
    if [[ ! -e "$WAS_NOT_ENABLED_MARKER" ]]; then
        systemctl enable "/usr/lib/systemd/system/krtek-daemon.service"
    fi
elif ! systemctl is-enabled --quiet krtek-daemon.service; then
    echo "Mullvad VPN is installed, and only one of the two can run, so Krtek is off. To use Krtek:"
    echo "  mullvad lockdown-mode set off"
    echo "  sudo systemctl disable --now mullvad-daemon"
    echo "  sudo systemctl enable --now krtek-daemon"
fi
rm -f "$WAS_RUNNING_MARKER" "$WAS_NOT_ENABLED_MARKER"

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
