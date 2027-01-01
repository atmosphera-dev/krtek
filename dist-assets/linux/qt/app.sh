#!/usr/bin/env bash
# The steps that are the same in all packages with the Qt app.
#
# Usage: app.sh build <build folder> <product version>
#        app.sh install <build folder> <service files> <root of the package>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"
action=$1
mkdir -p "$2"
build=$(cd "$2" && pwd)

# With the flags of the distribution, which its packaging tools put into the environment. No path of this
# computer gets into the program, and no compiler cache is used.
function build_app {
    local version=$1 flags
    flags="${CPPFLAGS:-} ${CXXFLAGS:-} -g0"
    flags+=" -ffile-prefix-map=$build=/krtek/build -ffile-prefix-map=$REPO_DIR=/krtek"
    # When GCC optimizes, it takes values in std::optional and std::variant that are never read for
    # ones that were forgotten.
    flags+=" -Wno-error=maybe-uninitialized"
    cmake -S "$REPO_DIR/desktop/qt" -B "$build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_PROJECT_INCLUDE="$SCRIPT_DIR/bytecode.cmake" \
        -DCMAKE_C_FLAGS="$flags" -DCMAKE_CXX_FLAGS="$flags" -DCMAKE_EXE_LINKER_FLAGS="${LDFLAGS:-}" \
        -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_SKIP_INSTALL_RPATH=ON \
        -DCMAKE_C_COMPILER_LAUNCHER= -DCMAKE_CXX_COMPILER_LAUNCHER= \
        -DBUILD_TESTING=OFF -DKRTEK_PRODUCT_VERSION="$version"
    cmake --build "$build"
}

function install_all {
    local service_files=$1 root=$2
    mkdir -p "$root"
    cp --recursive --no-dereference --preserve=mode,links "$service_files/." "$root"
    DESTDIR="$root" cmake --install "$build" --strip
}

case $action in
    build) build_app "$3" ;;
    install) install_all "$3" "$4" ;;
    *)
        echo "Unknown step: $action" >&2
        exit 1
        ;;
esac
