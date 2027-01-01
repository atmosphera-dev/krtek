#!/usr/bin/env bash
# Installs, uses, updates and removes a package of Krtek on a real system in a container: alone, with split
# DNS, beside NetworkManager and systemd-networkd, in the menus of NetworkManager, beside another WireGuard
# VPN, beside Mullvad VPN, on a bare system, and as an update of the package with the Electron app. Changes
# nothing outside of the container. Needs root, for the container.
#
# Usage: run.sh <debian|fedora|arch> <package> [<package with the Electron app> [<folder of pages.sh>]]
#        run.sh --going-back <debian|fedora|arch> <package> <older package>
#
# With --going-back, only the update from the older package and going back to it are checked.
set -euo pipefail

older=
if [[ $1 == --going-back ]]; then
    older=$(realpath "$4")
    set -- "$2" "$3"
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
distribution=$1
package=$(realpath "$2")
name="krtek-package-test-$distribution"

electron_package=${3:+$(realpath "$3")}
pages=${4:+$(realpath "$4")}

named_by_app=$(mktemp)

function remove_container {
    podman rm --force --time 1 "$name" > /dev/null 2>&1 || true
}

function clean_up {
    remove_container
    rm -f "$named_by_app"
}
trap clean_up EXIT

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

if [[ -n $older ]]; then
    start "$name" --volume "$older:/older/$(basename "$older"):ro"
    check prepare
    check prepare_older
    check entries_after_update
    check going_back
    echo "The update and going back work on $distribution"
    exit 0
fi

echo "== On a bare system"
python3 "$SCRIPT_DIR/named-by-app.py" --self-test
python3 "$SCRIPT_DIR/named-by-app.py" "$SCRIPT_DIR/../../desktop/qt" > "$named_by_app"
bare_options=(--volume "$named_by_app:/named-by-app:ro")
if [[ -n $pages ]]; then
    bare_options+=(--volume "$pages:/pages:ro" --volume "$(cd "$SCRIPT_DIR/../.." && pwd):$(cat "$pages/repository"):ro")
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
check broken_service
restart
check broken_service_after_reboot
restart
check alone_after_reboot
check split_dns
check beside_network_manager
check entries_in_menus
check beside_networkd
check beside_vpn
check beside_mullvad
restart
check beside_mullvad_after_reboot
check no_known_faults || { echo "Only known faults of the service were found on $distribution"; exit 1; }
echo "All checks passed on $distribution"
