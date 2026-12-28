#!/usr/bin/env bash
# Installs, uses, updates and removes a package of Krtek on a real system in a container: alone, with split
# DNS, beside another WireGuard VPN, and beside Mullvad VPN. Changes nothing outside of the container. Needs root, for the container.
#
# Usage: run.sh <debian|fedora|arch> <package>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
distribution=$1
package=$(realpath "$2")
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

podman run --detach --name "$name" --privileged --systemd always \
    --volume "$SCRIPT_DIR:/test:ro" --volume "$package:/package/$(basename "$package"):ro" \
    "$name" /sbin/init > /dev/null
wait_for_boot

check alone
podman restart --time 20 "$name" > /dev/null
wait_for_boot
check alone_after_reboot
check split_dns
check beside_vpn
check beside_mullvad
podman restart --time 20 "$name" > /dev/null
wait_for_boot
check beside_mullvad_after_reboot
echo "All checks passed on $distribution"
