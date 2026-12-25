#!/usr/bin/env bash
set -eu

chmod u+s "/usr/bin/krtek-exclude"

systemctl enable "/usr/lib/systemd/system/krtek-daemon.service"
# Krtek takes over the firewall when it starts. If Mullvad VPN is installed, it may be blocking the
# internet on purpose, even when it is stopped. Then only start Krtek again if it ran before the
# upgrade, and otherwise leave it to the user.
MULLVAD_UNIT="/usr/lib/systemd/system/mullvad-daemon.service"
WAS_RUNNING_MARKER="/run/krtek-daemon-was-running"
if [[ ! -e "$MULLVAD_UNIT" || -e "$WAS_RUNNING_MARKER" ]]; then
    systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
else
    echo "Mullvad VPN is installed, and only one of the two can run. To use Krtek, turn off"
    echo "mullvad-daemon.service and start krtek-daemon.service."
fi
rm -f "$WAS_RUNNING_MARKER"
systemctl enable "/usr/lib/systemd/system/krtek-early-boot-blocking.service"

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
