#!/usr/bin/env bash
# Fails if the distribution's own check finds a kind of error in a package that it doesn't find in the
# package with the Electron app. Runs in a container.
#
# Usage: lint.sh <debian|fedora|arch> <package> <package with the Electron app>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# The kinds of errors, each once. The tools fail if they find any, so that says nothing. But they always
# have something to say about these packages.
function errors {
    local report=/report
    case $1 in
        debian) lintian --allow-root --tag-display-limit 0 "$2" ;;
        fedora) rpmlint "$2" ;;
        arch) namcap --machine-readable "$2" ;;
    esac > "$report" || true
    [[ -s $report ]] || { echo "There is no report about $2" >&2; exit 1; }
    case $1 in
        debian) sed -n 's/^E: [^:]*: \([^ ]*\).*/\1/p' "$report" ;;
        fedora) sed -n 's/^[^ ]*: E: \([^ ]*\).*/\1/p' "$report" ;;
        arch) sed -n 's/^[^ ]* E: \([^ ]*\).*/\1/p' "$report" ;;
    esac | sort --unique
}

if [[ $1 == inside ]]; then
    case $2 in
        debian) apt-get update && apt-get install --yes --no-install-recommends lintian ;;
        fedora) dnf install --assumeyes rpmlint ;;
        arch) pacman --sync --refresh --sysupgrade --noconfirm namcap ;;
    esac > /install.log 2>&1 || { cat /install.log >&2; exit 1; }
    errors "$2" /new/* > /new-errors
    errors "$2" /old/* > /old-errors
    # Or the report looks different by now, and nothing was compared.
    [[ -s /old-errors ]] || { echo "No error could be read from the report about the old package" >&2; exit 1; }
    echo "Errors in the package:"
    cat /new-errors
    comm -23 /new-errors /old-errors > /added
    if [[ -s /added ]]; then
        echo "The package with the Electron app doesn't have these:"
        cat /added
        exit 1
    fi
    echo "The package with the Electron app has all of them"
    exit
fi

image=$(sed -n 's/^FROM \([^ ]*\) AS bare$/\1/p' "$SCRIPT_DIR/$1.Containerfile")
podman run --rm --volume "$SCRIPT_DIR:/test:ro" \
    --volume "$(realpath "$2"):/new/$(basename "$2"):ro" \
    --volume "$(realpath "$3"):/old/$(basename "$3"):ro" \
    "$image" /test/lint.sh inside "$1"
