#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks the client against the installed service, in a virtual machine that is only for tests. The
# service must not reach the network, so that nothing here gets to Mullvad.
# shellcheck source=SCRIPTDIR/../../scripts/guest-env
source "$(dirname "${BASH_SOURCE[0]}")/../../scripts/guest-env"

# As systemd shows "any" and "localhost".
denied=$(systemctl show krtek-daemon --property=IPAddressDeny --value)
allowed=$(systemctl show krtek-daemon --property=IPAddressAllow --value)
if [[ " $denied " != *" 0.0.0.0/0 "* || " $denied " != *" ::/0 "* ]] ||
    grep -qvE '^(127\.0\.0\.0/8|::1/128|)$' <<<"${allowed// /$'\n'}"; then
    echo "The service can reach the network. Make a drop-in for krtek-daemon.service with" >&2
    printf '[Service]\nIPAddressDeny=any\nIPAddressAllow=localhost\n' >&2
    exit 2
fi
exec build-dev/tests/check-real-service sudo systemctl restart krtek-daemon
