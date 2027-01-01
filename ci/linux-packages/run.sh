#!/usr/bin/env bash
# Installs, uses, updates and removes a package of Krtek on a real system in a container: alone, with split
# DNS, beside NetworkManager and systemd-networkd, in the menus of NetworkManager, beside another WireGuard
# VPN, and beside Mullvad VPN. Changes nothing outside of the container. Needs root, for the container.
#
# Usage: run.sh <debian|fedora|arch> <package> [older package]
#
# With an older package, only the update from that one and going back to it are checked.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
distribution=$1
package=$(realpath "$2")
older=${3:+$(realpath "$3")}
name="krtek-package-test-$distribution"

podman build --quiet --tag "$name" --file "$SCRIPT_DIR/$distribution.Containerfile" "$SCRIPT_DIR"

function remove_container {
    podman rm --force --time 1 "$name" > /dev/null 2>&1 || true
}
remove_container
trap remove_container EXIT

function wait_for_boot {
    podman exec "$name" timeout 60 sh -c \
        'until systemctl is-system-running 2> /dev/null | grep -qE "running|degraded"; do sleep 0.5; done'
}

function check {
    podman exec "$name" /test/check.sh "$distribution" "$@"
}

volumes=(--volume "$SCRIPT_DIR:/test:ro" --volume "$package:/package/$(basename "$package"):ro")
if [[ -n $older ]]; then
    volumes+=(--volume "$older:/older/$(basename "$older"):ro")
fi
podman run --detach --name "$name" --privileged --systemd always "${volumes[@]}" \
    "$name" /sbin/init > /dev/null
wait_for_boot

if [[ -n $older ]]; then
    check entries_after_update
    check going_back
    echo "The update and going back work on $distribution"
    exit 0
fi

check alone
check broken_service
podman restart --time 20 "$name" > /dev/null
wait_for_boot
check broken_service_after_reboot
podman restart --time 20 "$name" > /dev/null
wait_for_boot
check alone_after_reboot
check split_dns
check beside_network_manager
check entries_in_menus
check beside_networkd
check beside_vpn
check beside_mullvad
podman restart --time 20 "$name" > /dev/null
wait_for_boot
check beside_mullvad_after_reboot
echo "All checks passed on $distribution"
