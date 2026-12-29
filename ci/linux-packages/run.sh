#!/usr/bin/env bash
# Installs, uses, updates and removes a package of Krtek on a real system in a container: alone, beside
# another WireGuard VPN, beside Mullvad VPN, on a bare system, and as an update of the package with the
# Electron app. Changes nothing outside of the container. Needs root, for the container.
#
# Usage: run.sh <debian|fedora|arch> <package> [<package with the Electron app> [<folder of pages.sh>]]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
distribution=$1
package=$(realpath "$2")
name="krtek-package-test-$distribution"

electron_package=${3:+$(realpath "$3")}
pages=${4:+$(realpath "$4")}

function remove_container {
    podman rm --force --time 1 "$name" > /dev/null 2>&1 || true
}
trap remove_container EXIT

function wait_for_boot {
    podman exec "$name" timeout 60 sh -c \
        'until systemctl is-system-running 2> /dev/null | grep -qE "running|degraded"; do sleep 0.5; done'
}

function restart {
    podman restart --time 20 "$name" > /dev/null
    wait_for_boot
}

function check {
    podman exec "$name" /test/check.sh "$distribution" "$@"
}

# start <image: tag or tag-bare> <more options for podman...>
function start {
    local image=$1
    shift
    remove_container
    podman run --detach --name "$name" --privileged --systemd always \
        --volume "$SCRIPT_DIR:/test:ro" --volume "$package:/package/$(basename "$package"):ro" "$@" \
        "$image" /sbin/init > /dev/null
    wait_for_boot
}

podman build --quiet --tag "$name-bare" --target bare --file "$SCRIPT_DIR/$distribution.Containerfile" "$SCRIPT_DIR"
podman build --quiet --tag "$name" --file "$SCRIPT_DIR/$distribution.Containerfile" "$SCRIPT_DIR"

echo "== On a bare system"
bare_options=()
if [[ -n $pages ]]; then
    bare_options=(--volume "$pages:/pages:ro" --volume "$(cd "$SCRIPT_DIR/../.." && pwd):$(cat "$pages/repository"):ro")
fi
start "$name-bare" "${bare_options[@]}"
check bare

if [[ -n $electron_package ]]; then
    echo "== As an update of the package with the Electron app"
    start "$name" --volume "$electron_package:/electron-package/$(basename "$electron_package"):ro"
    check prepare
    check from_electron
fi

echo "== Alone, and beside others"
start "$name"
check prepare
check alone
restart
check alone_after_reboot
check beside_vpn
check beside_mullvad
restart
check beside_mullvad_after_reboot
echo "All checks passed on $distribution"
