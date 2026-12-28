#!/usr/bin/env bash
# Makes the package for Arch Linux from the Debian package. Needs makepkg, so it runs on Arch.
#
# Usage: build.sh <Krtek-..._amd64.deb> <directory for the result>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# The version of the Debian package in the form of Arch, with the same order: `2026.5beta1` comes
# before `2026.5`, and a build from after that, `2026.5.dev20261227100247.480d1e`, behind it.
function arch_version {
    local version=$1
    version=${version//\~/}
    version=${version//-dev-/.dev}
    echo "${version//-/.}"
}

function deb_version {
    bsdtar -xOf "$1" 'control.tar.*' | bsdtar -xOf - ./control | sed -n 's/^Version: //p'
}

if [[ "${1:-}" == "--arch-version" ]]; then
    arch_version "$2"
    exit
fi

deb=$(realpath "$1")
mkdir -p "$2"
result=$(realpath "$2")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

name=$(basename "$deb")
cp "$deb" "$SCRIPT_DIR/krtek.install" "$work/"
sed -e "s/@PKGVER@/$(arch_version "$(deb_version "$deb")")/" \
    -e "s/@DEB@/$name/" \
    -e "s/@SHA256@/$(sha256sum "$deb" | cut -d' ' -f1)/" \
    "$SCRIPT_DIR/PKGBUILD" > "$work/PKGBUILD"
cd "$work"
# The dependencies are only needed to run it.
PKGDEST="$result" makepkg --nodeps
