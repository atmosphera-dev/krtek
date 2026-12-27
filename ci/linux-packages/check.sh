#!/usr/bin/env bash
# Runs inside the container. See run.sh.
#
# Usage: check.sh <debian|fedora|arch> <scenario>
set -euo pipefail

distribution=$1
package=(/package/*)
state=/var/tmp/state
mkdir -p "$state"
# AppArmor on the computer around the container may forbid `wg` to read its keys, by its path.
cp "$(command -v wg)" /usr/local/bin/wg-for-tests

function fail {
    echo "FAIL $*" >&2
    systemctl --no-pager status krtek-daemon krtek-early-boot-blocking mullvad-daemon >&2 || true
    journalctl --boot --no-pager --unit krtek-daemon --lines 30 >&2 || true
    exit 1
}

function pass {
    echo "PASS $*"
}

# expect <what> <command...>
function expect {
    local what=$1
    shift
    "$@" > "$state/output" 2>&1 || { cat "$state/output" >&2; fail "$what"; }
    pass "$what"
}

function expect_not {
    local what=$1
    shift
    if "$@" > "$state/output" 2>&1; then
        cat "$state/output" >&2
        fail "$what"
    fi
    pass "$what"
}

function within {
    local seconds=$1
    shift
    for _ in $(seq $((seconds * 2))); do
        if "$@" > /dev/null 2>&1; then return 0; fi
        sleep 0.5
    done
    return 1
}

function install_krtek {
    case $distribution in
        debian) dpkg --install "${package[0]}" ;;
        fedora) rpm --upgrade --replacepkgs --verbose "${package[0]}" ;;
        arch) pacman --upgrade --noconfirm "${package[0]}" ;;
    esac
}

function remove_krtek {
    case $distribution in
        debian) dpkg --remove krtek ;;
        fedora) rpm --erase krtek ;;
        arch) pacman --remove --noconfirm krtek-bin ;;
    esac
}

function install_mullvad {
    case $distribution in
        debian) dpkg --install /mullvad.deb ;;
        fedora) rpm --install /mullvad.rpm ;;
        arch) pacman --sync --noconfirm mullvad-vpn-daemon ;;
    esac
    systemctl enable --now mullvad-daemon
    within 20 mullvad status
    # So that it has firewall rules. The local network stays reachable.
    mullvad lan set allow
    mullvad lockdown-mode set on
    within 10 nft list table inet mullvad
}

# Everything about networks and services that a package could change.
function snapshot {
    local directory="$state/$1"
    rm -rf "$directory"
    mkdir -p "$directory"
    # IPv6 addresses need a moment.
    within 10 sh -c '! ip address show | grep tentative'
    nft --stateless list ruleset > "$directory/firewall"
    for family in -4 -6; do
        ip "$family" rule > "$directory/rules$family"
        ip "$family" route show table all | sed 's/ expires [0-9]*sec//' | sort > "$directory/routes$family"
    done
    ip -brief link > "$directory/links"
    ip -brief address > "$directory/addresses"
    cp --dereference /etc/resolv.conf "$directory/resolv.conf"
    systemctl list-unit-files --no-legend | grep -v krtek | sort > "$directory/units"
    systemctl show --property ActiveState --property MainPID --property NRestarts mullvad-daemon \
        > "$directory/mullvad"
    find /etc/systemd -name '*krtek*' | sort > "$directory/links-to-units"
    # Not what the system counts and learns by itself.
    sysctl --all 2> /dev/null | grep '^net\.' \
        | grep -vE 'nf_conntrack_count|neigh|random|(tcp|udp)_mem|tcp_fastopen_key' | sort > "$directory/sysctl"
}

function expect_same {
    local what=$1
    diff --recursive "$state/$2" "$state/$3" > "$state/output" || { cat "$state/output" >&2; fail "$what"; }
    pass "$what"
}

function is_off {
    ! systemctl is-active --quiet krtek-daemon \
        && ! systemctl is-active --quiet krtek-early-boot-blocking \
        && ! systemctl is-enabled --quiet krtek-daemon \
        && ! systemctl is-enabled --quiet krtek-early-boot-blocking \
        && ! pgrep --exact krtek-daemon
}

function is_enabled {
    systemctl is-enabled --quiet krtek-daemon && systemctl is-enabled --quiet krtek-early-boot-blocking
}

function is_running {
    # One that hangs is active, too.
    systemctl is-active --quiet krtek-daemon && timeout 5 krtek status
}

function daemon_pid {
    systemctl show --property MainPID --value krtek-daemon
}

function is_not_enabled {
    ! systemctl is-enabled --quiet krtek-daemon \
        && ! systemctl is-enabled --quiet krtek-early-boot-blocking
}

function leaves_nothing {
    ! nft list tables | grep krtek \
        && ! ip rule | grep -vE 'lookup (local|main|default)' \
        && ! ip link show krtek-wg \
        && ! find /etc/systemd /usr/lib/systemd/system -name '*krtek*' | grep . \
        && ! command -v krtek-daemon
}

function is_connected {
    [[ "$(krtek wireguard status)" =~ ^WireGuard:\ *Connected ]]
}

function reaches_home {
    ping -c 1 -W 2 "$@" 192.168.50.20
}

# A WireGuard server with a network behind it, over a cable of its own.
function start_home {
    mkdir -p /home-server
    cd /home-server
    if [[ ! -e server.key ]]; then
        (umask 077; wg-for-tests genkey > server.key; wg-for-tests genkey > client.key)
        cat > client.conf <<END
[Interface]
PrivateKey = $(cat client.key)
Address = 10.9.0.2/32
[Peer]
PublicKey = $(wg-for-tests pubkey < server.key)
AllowedIPs = 192.168.50.0/24
Endpoint = 198.51.100.22:51820
END
    fi
    ip netns add home
    ip link add cable type veth peer name far netns home
    ip address add 198.51.100.1/24 dev cable
    ip link set cable up
    ip -n home address add 198.51.100.22/24 dev far
    ip -n home link set far up
    ip -n home link set lo up
    ip -n home link add server type wireguard
    ip netns exec home wg-for-tests set server listen-port 51820 private-key server.key \
        peer "$(wg-for-tests pubkey < client.key)" allowed-ips 10.9.0.2/32
    ip -n home address add 10.9.0.1/24 dev server
    ip -n home link set server up
    ip -n home address add 192.168.50.20/32 dev lo
    cd /
}

# Counts what is for home and arrives at the other end of the cable without the tunnel, while a command
# runs and two programs keep sending. One of them has bound its socket to the cable. Fails if the
# command does.
function packets_outside {
    local result=0
    ip netns exec home nft --file - <<END
table netdev outside
delete table netdev outside
table netdev outside {
    counter to-home { }
    chain arriving {
        type filter hook ingress device "far" priority 0;
        ip daddr 192.168.50.0/24 counter name to-home
        arp daddr ip 192.168.50.0/24 counter name to-home
    }
}
END
    ping -i 0.1 192.168.50.20 > /dev/null 2>&1 &
    ping -i 0.1 -I cable 192.168.50.20 > /dev/null 2>&1 &
    sleep 1
    "$@" >&2 || result=$?
    sleep 2
    pkill ping || true
    ip netns exec home nft list counter netdev outside to-home | sed -n 's/.*packets \([0-9]*\) bytes.*/\1/p'
    return "$result"
}

function alone {
    local packets pid
    start_home
    snapshot before
    expect "can be installed" install_krtek
    if [[ $distribution == arch ]]; then
        # As usual there.
        expect "the services are off after installing" is_off
        snapshot installed
        expect_same "installing changes nothing" before installed
        expect "removing it unused works" remove_krtek
        snapshot removed
        expect_same "removing it unused changes nothing" before removed
        expect_not "nothing was used" test -e /etc/krtek
        install_krtek > /dev/null 2>&1
        expect "one command turns it on" systemctl enable --now krtek-daemon
    fi
    expect "the services are enabled" is_enabled
    expect "the daemon runs" within 30 is_running
    expect "the internet is not blocked" within 20 \
        curl --fail --silent --output /dev/null --max-time 5 https://github.com

    expect "a tunnel can be imported" sh -c 'krtek wireguard import - < /home-server/client.conf'
    expect_not "its ranges are blocked while it is off" reaches_home
    expect_not "also for a socket that is bound to an interface" reaches_home -I cable
    krtek wireguard on > /dev/null
    expect "it connects" within 20 is_connected
    expect "home answers" within 10 reaches_home

    cp /etc/krtek/settings.json "$state/settings.json"
    pid=$(daemon_pid)
    packets=$(packets_outside install_krtek)
    [[ $packets == 0 ]] || fail "nothing gets out during an update, but $packets packets did"
    pass "nothing gets out during an update"
    expect_not "the daemon was restarted" test "$(daemon_pid)" == "$pid"
    expect "the daemon runs after an update" within 30 is_running
    expect "the services are still enabled" is_enabled
    expect "the settings are the same" cmp /etc/krtek/settings.json "$state/settings.json"
    expect "it connects again" within 20 is_connected

    systemctl kill --signal=SIGSTOP krtek-daemon
    packets=$(packets_outside install_krtek)
    [[ $packets == 0 ]] || fail "nothing gets out when the daemon hangs, but $packets packets did"
    pass "nothing gets out when the daemon hangs during an update"
    expect "the daemon runs again" within 30 is_running

    systemctl disable krtek-daemon > /dev/null 2>&1
    install_krtek > /dev/null 2>&1
    expect "a daemon that was started by hand runs after an update" within 30 is_running
    expect "and is not enabled by it" is_not_enabled
    systemctl enable krtek-daemon > /dev/null 2>&1
}

function alone_after_reboot {
    local packets
    expect "the daemon runs after a reboot" within 30 is_running
    start_home
    expect "the tunnel connects by itself" within 60 is_connected
    expect "home answers" within 10 reaches_home
    expect "it can be removed" remove_krtek
    expect "nothing is left" leaves_nothing
    # Which also shows that the counting above works.
    packets=$(packets_outside true)
    [[ $packets -gt 0 ]] || fail "the ranges are free again"
    pass "the ranges are free again"
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
}

function beside_mullvad {
    install_mullvad
    snapshot before
    expect "can be installed beside Mullvad VPN" install_krtek
    expect "the services are off" is_off
    snapshot installed
    expect_same "Mullvad VPN and the network are as before" before installed

    systemctl start krtek-daemon || true
    sleep 3
    expect "started all the same, it steps back" is_off
    snapshot started
    expect_same "and changes nothing" before started
    expect "can be updated" install_krtek
    expect "the services are still off" is_off
    snapshot updated
    expect_same "an update changes nothing" before updated
}

function beside_mullvad_after_reboot {
    expect "Mullvad VPN runs after a reboot" within 30 nft list table inet mullvad
    expect "Krtek does not" is_off
    expect_not "and has never run" test -e /etc/krtek
    snapshot before
    expect "can be removed" remove_krtek
    snapshot removed
    expect_same "removing it changes nothing" before removed

    install_krtek > /dev/null 2>&1
    mullvad lockdown-mode set off > /dev/null
    systemctl disable --now mullvad-daemon > /dev/null 2>&1
    expect "the commands from the message turn it on" systemctl enable --now krtek-daemon
    expect "the daemon runs" within 30 is_running
    expect "it is enabled" is_enabled
    install_krtek > /dev/null 2>&1
    expect "the daemon runs after an update" within 30 is_running
    expect "and is still enabled" is_enabled
}

"$2"
