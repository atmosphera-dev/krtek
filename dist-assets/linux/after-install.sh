#!/usr/bin/env bash
set -eu

chmod u+s "/usr/bin/krtek-exclude"

# So that they leave Krtek's interfaces alone from now on, without a restart. They have no say in whether the
# installation works.
function reload_network_managers {
    if systemctl --quiet is-active NetworkManager.service; then
        timeout 10 nmcli general reload conf || echo "Failed to reload the settings of NetworkManager"
    fi
    if systemctl --quiet is-active systemd-networkd.service; then
        timeout 10 networkctl reload || echo "Failed to reload the settings of systemd-networkd"
    fi
}
reload_network_managers

# Its new rules have to count before krtek-network-manager.service takes its names on the bus.
busctl call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig > /dev/null 2>&1 || true

# An upgrade keeps the services as they were. The first installation turns them on.
UPGRADE_MARKER="/run/krtek-upgrade"
WAS_RUNNING_MARKER="/run/krtek-daemon-was-running"
if [[ -e "$UPGRADE_MARKER" ]]; then
    systemctl daemon-reload
    if [[ -e "$WAS_RUNNING_MARKER" ]]; then
        systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
    fi
else
    systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
    # Later than the start, or the early boot unit, which is enabled as well, would run now.
    systemctl enable "/usr/lib/systemd/system/krtek-daemon.service"
fi
rm -f "$UPGRADE_MARKER" "$WAS_RUNNING_MARKER"

# Electron only: begin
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
# Electron only: end
