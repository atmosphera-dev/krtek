#!/usr/bin/env bash
set -eu

chmod u+s "/usr/bin/krtek-exclude"

systemctl enable "/usr/lib/systemd/system/krtek-daemon.service"
systemctl start krtek-daemon.service || echo "Failed to start krtek-daemon.service"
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
