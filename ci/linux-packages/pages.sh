#!/usr/bin/env bash
# Builds the program that opens every page of the Qt app, for run.sh. On the distribution that the
# package is for, from the build folder of that package.
#
# Usage: pages.sh <build folder> <folder for the result>
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
build=$1
result=$2

# The flags for the linker on Fedora ask for these, which rpmbuild sets.
export RPM_ARCH=${RPM_ARCH:-$(uname -m)} RPM_PACKAGE_NAME=krtek RPM_PACKAGE_VERSION=0 RPM_PACKAGE_RELEASE=0

cmake -S "$REPO_DIR/desktop/qt" -B "$build" -DBUILD_TESTING=ON
cmake --build "$build" --target krtek-pictures
mkdir -p "$result"
cp "$build/tests/krtek-pictures" "$result/"
# The one library that the app itself doesn't need.
cp --dereference "$(ldd "$result/krtek-pictures" | sed -n 's/.*libQt6Test.so.6 => \([^ ]*\) .*/\1/p')" "$result/"
# The program looks there for the stand-in for the service.
echo "$REPO_DIR" > "$result/repository"
