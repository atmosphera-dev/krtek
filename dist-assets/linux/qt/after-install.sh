#!/usr/bin/env bash

# Left by the package with the Electron app. The profile was for Electron's sandbox.
if [[ -e /etc/apparmor.d/krtek ]]; then
    apparmor_parser -R /etc/apparmor.d/krtek &> /dev/null || true
    rm -f /etc/apparmor.d/krtek || echo "Failed to delete apparmor profile"
fi
