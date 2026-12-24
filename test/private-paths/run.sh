#!/bin/sh
# See README.md. Run as root in a disposable VM.
cd "$(dirname "$0")" && exec python3 run.py "$@"
