#!/usr/bin/env bash
# Prints a script of the package with the Electron app without what is only for Electron. If there is
# a file of the same name next to this one, it comes behind that.
#
# Usage: maintainer-script.sh <before-install|after-install|before-remove|after-remove>
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script=$SCRIPT_DIR/../$1.sh
addition=$SCRIPT_DIR/$1.sh

sed '/^# Electron only: begin$/,/^# Electron only: end$/d' "$script"
if [[ -e "$addition" ]]; then
    echo
    # Without its first line, which names the shell.
    tail --lines +2 "$addition"
fi
