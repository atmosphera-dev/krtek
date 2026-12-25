#!/bin/sh
# Prepares a disposable Arch VM: packages, then the daemon and the engine in $PP_BIN,
# and marks the machine as one the tests may take over. Upgrades all packages.
# Usage, as an ordinary user with sudo: setup.sh --this-vm-is-disposable [NAME=PATCH ...]
# Each NAME=PATCH also builds a daemon with that patch as mullvad-daemon-NAME.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
if [ "${1:-}" != --this-vm-is-disposable ]; then
    echo "This upgrades the machine and lets the tests take over its network. Read README.md." >&2
    exit 2
fi
shift
sudo python3 "$here/guard.py" prepare
repo=$(cd "$here/../.." && pwd)
bin=${PP_BIN:-/home/tester/work/bin}
export CARGO_PROFILE_DEV_DEBUG=0 TMPDIR="${TMPDIR:-$HOME/work/tmp}"
mkdir -p "$bin" "$TMPDIR"

sudo pacman -Syu --needed --noconfirm base-devel git rustup protobuf dbus libnftnl libmnl nftables \
    wireguard-tools bind openresolv networkmanager wpa_supplicant iwd hostapd iw python clang bpf libbpf
rustup toolchain install "$(sed -n 's/^channel = "\(.*\)"/\1/p' "$repo/rust-toolchain.toml")" --profile minimal

# `set -e` does not reach into a function called with `||`, so chain the steps:
# a failed build must never install the previous one under a new name.
build_daemon() {
    rm -f "$bin/$1"
    (cd "$repo" && cargo build -p mullvad-daemon) &&
        install "$repo/target/debug/mullvad-daemon" "$bin/$1"
}

(cd "$repo" && cargo build -p mullvad-cli -p mullvad-exclude)
install "$repo/target/debug/mullvad" "$bin/mullvad"
sudo install -o root -m 4755 "$repo/target/debug/mullvad-exclude" "$bin/mullvad-exclude"
if [ -d "$repo/krtek-native-paths" ]; then
    (cd "$repo" && cargo build -p krtek-native-paths --example native-paths)
    install "$repo/target/debug/examples/native-paths" "$bin/"
fi
build_daemon mullvad-daemon
for pair in "$@"; do
    git -C "$repo" apply "${pair#*=}"
    build_daemon "mullvad-daemon-${pair%%=*}" || { git -C "$repo" apply -R "${pair#*=}"; exit 1; }
    git -C "$repo" apply -R "${pair#*=}"
done
(cd "$here/engine" && cargo build --release --target-dir "$repo/target/engine")
install "$repo/target/engine/release/private-paths-engine" "$bin/"
sudo python3 "$here/guard.py" mark
