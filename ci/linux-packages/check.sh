#!/usr/bin/env bash
# Runs inside the container. See run.sh.
#
# Usage: check.sh <debian|fedora|arch> <scenario>
set -euo pipefail

distribution=$1
package=(/package/*)
# Only for the scenarios that need them. See run.sh.
electron_package=(/electron-package/*)
state=/var/tmp/state
app_id=io.github.alexindigo.krtek
tester_config=/home/tester/.config
mkdir -p "$state"

# AppArmor on the computer around the container may forbid them to read keys and to set `sysctl`, by
# their paths.
for tool in wg wg-quick; do
    if command -v "$tool" > /dev/null; then cp "$(command -v "$tool")" "/usr/local/bin/$tool-for-tests"; fi
done

function fail {
    echo "FAIL $*" >&2
    systemctl --no-pager status krtek-daemon krtek-early-boot-blocking krtek-network-manager mullvad-daemon >&2 \
        || true
    journalctl --boot --no-pager --unit krtek-daemon --lines 30 >&2 || true
    journalctl --boot --no-pager --unit krtek-network-manager --lines 30 >&2 || true
    exit 1
}

function pass {
    echo "PASS $*"
}

# Runs a command, and keeps in `result` how that ended. Each failure in a function counts then. Bash
# forgets `errexit` in a function after "if" and before "||" or "&&", and only its last command would
# count. So this can't stand there, either.
function try {
    set +e
    (set -e; "$@")
    result=$?
    set -e
}

# expect <what> <command...>
function expect {
    local what=$1 result
    shift
    try "$@" > "$state/output" 2>&1
    [[ $result == 0 ]] || { cat "$state/output" >&2; fail "$what"; }
    pass "$what"
}

function expect_not {
    local what=$1 result
    shift
    try "$@" > "$state/output" 2>&1
    [[ $result != 0 ]] || { cat "$state/output" >&2; fail "$what"; }
    pass "$what"
}

# A fault of the service that was understood before. The checks go on to find others, but in the end they
# have failed.
function known_fault {
    echo "KNOWN FAULT OF THE SERVICE $*" | tee -a "$state/known-faults" >&2
}

function no_known_faults {
    [[ ! -e "$state/known-faults" ]] || { cat "$state/known-faults" >&2; return 1; }
}

function within {
    local seconds=$1 result
    shift
    for _ in $(seq $((seconds * 2))); do
        try "$@" > /dev/null 2>&1
        [[ $result != 0 ]] || return 0
        sleep 0.5
    done
    return 1
}

# Without the network: some tests have none.
function install_file {
    case $distribution in
        debian) dpkg --install "$1" ;;
        fedora) rpm --upgrade --replacepkgs --oldpackage --verbose "$1" ;;
        arch) pacman --upgrade --noconfirm "$1" ;;
    esac
}

# install_krtek [package]
function install_krtek {
    install_file "${1:-${package[0]}}"
}

# What runs before the files of a package are installed.
function script_before_installing {
    case $distribution in
        debian) dpkg-deb --ctrl-tarfile "$1" | tar --extract --to-stdout ./preinst ;;
        fedora) rpm --query --package --scripts "$1" ;;
        arch) bsdtar -xOf "$1" .INSTALL ;;
    esac
}

# The first builds had no limit of time for the answer of the service.
function waits_for_ever {
    script_before_installing "$1" > "$state/script"
    grep --quiet 'krtek-setup prepare-restart' "$state/script" \
        && ! grep --quiet 'timeout .*krtek-setup prepare-restart' "$state/script"
}

# From the distribution, what a package needs.
function install_what_it_needs {
    local needs
    case $distribution in
        debian)
            needs=$(dpkg-deb --field "$1" Depends)
            [[ -z $needs ]] || apt-get satisfy --yes --no-install-recommends "$needs"
            ;;
        fedora)
            rpm --query --package --requires "$1" | grep -v '^rpmlib(' | sort --unique \
                | xargs --delimiter '\n' dnf install --assumeyes --setopt install_weak_deps=False
            ;;
        arch)
            bsdtar -xOf "$1" .PKGINFO | sed -n 's/^depend = //p' \
                | xargs pacman --sync --noconfirm --needed
            ;;
    esac
}

function install_from_distribution {
    case $distribution in
        debian) apt-get install --yes --no-install-recommends "$@" ;;
        fedora) dnf install --assumeyes --setopt install_weak_deps=False "$@" ;;
        arch) pacman --sync --noconfirm --needed "$@" ;;
    esac
}

function prepare {
    expect "what the package needs is there" install_what_it_needs "${package[0]}"
}

function prepare_older {
    local older
    older=(/older/*)
    expect "what the older package needs is there" install_what_it_needs "${older[0]}"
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

# Without what has Krtek's name, or belongs to its routing tables.
function of_others {
    grep -vE 'krtek|(table|lookup) (27506|27512|12395)( |$)' || true
}

# Everything about networks and services that Krtek could change for others.
function snapshot {
    local directory="$state/$1"
    rm -rf "$directory"
    mkdir -p "$directory"
    # IPv6 addresses need a moment.
    within 10 sh -c '! ip address show | grep tentative'
    nft list tables | of_others | while read -r table; do
        # Without quotes, because it is more than one word.
        # shellcheck disable=SC2086
        nft --stateless list $table
    done > "$directory/firewall"
    for family in -4 -6; do
        # In their order, but without their numbers: a VPN that connects again gets others.
        ip "$family" rule | of_others | sed 's/^[0-9]*://' > "$directory/rules$family"
        ip "$family" route show table all | of_others \
            | sed 's/ expires [0-9]*sec//' | sort > "$directory/routes$family"
    done
    ip -brief link | of_others > "$directory/links"
    ip -brief address | of_others > "$directory/addresses"
    cp --dereference /etc/resolv.conf "$directory/resolv.conf"
    systemctl list-unit-files --no-legend | of_others | sort > "$directory/units"
    systemctl show --property ActiveState --property MainPID --property NRestarts mullvad-daemon \
        > "$directory/mullvad"
    # Not what the system counts and learns by itself.
    sysctl --all 2> /dev/null | grep '^net\.' | of_others \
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
        && ! systemctl is-active --quiet krtek-network-manager \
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
        && ! find /etc/systemd /usr/lib/systemd /usr/lib/NetworkManager /usr/share/dbus-1 /run/NetworkManager \
            -iname '*krtek*' | grep . \
        && no_program \
        && ! command -v krtek-daemon
}

# Whose the tables are that can outlive the service. Needs Linux 6.9.
function owners {
    local table
    for table in $(nft list tables inet | grep -oE 'krtek(-private)?$'); do
        nft list table inet "$table" | grep -oE 'flags [a-z,]+' || echo "flags none"
    done | sort --unique
}

function can_own {
    printf '%s\n' 6.9 "$(uname -r)" | sort --version-sort --check=quiet
}

function has_no_tables {
    ! nft list tables | grep krtek
}

function is_online {
    curl --fail --silent --output /dev/null --max-time 5 https://github.com
}

function is_connected {
    [[ "$(krtek wireguard status)" =~ ^WireGuard:\ *Connected ]]
}

function reaches_home {
    ping -c 1 -W 2 "$@" 192.168.50.20
}

# A WireGuard server with a network behind it, over a cable of its own.
#
# start_home [address of the server]
function start_home {
    local address=${1:-198.51.100.22}
    mkdir -p /home-server
    cd /home-server
    if [[ ! -e server.key ]]; then
        (umask 077; wg-for-tests genkey > server.key; wg-for-tests genkey > client.key)
    fi
    cat > client.conf <<END
[Interface]
PrivateKey = $(cat client.key)
Address = 10.9.0.2/32
[Peer]
PublicKey = $(wg-for-tests pubkey < server.key)
AllowedIPs = 192.168.50.0/24
Endpoint = $address:51820
END
    ip netns delete home 2> /dev/null || true
    # The kernel removes it together with its other end, but a moment later.
    ip link delete cable 2> /dev/null || true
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

# The server of another VPN at the other end of the same cable, and that VPN's configuration. Only
# through this VPN, 203.0.113.22 can be reached.
function prepare_vpn {
    local server client
    server=$(wg-for-tests genkey)
    client=$(wg-for-tests genkey)
    ip -n home link add vpn-server type wireguard
    ip netns exec home wg-for-tests set vpn-server listen-port 51821 private-key <(echo "$server") \
        peer "$(wg-for-tests pubkey <<< "$client")" allowed-ips 10.8.0.2/32
    ip -n home address add 10.8.0.1/24 dev vpn-server
    ip -n home link set vpn-server up
    ip -n home address add 203.0.113.22/32 dev lo
    mkdir -p /etc/wireguard
    (umask 077; cat > /etc/wireguard/vpn.conf) <<END
[Interface]
PrivateKey = $client
Address = 10.8.0.2/32
[Peer]
PublicKey = $(wg-for-tests pubkey <<< "$server")
AllowedIPs = 0.0.0.0/0
Endpoint = 198.51.100.22:51821
END
}

function vpn_works {
    ping -c 1 -W 2 203.0.113.22
}

# Counts what is for home and arrives at the other end of the cable without the tunnel, or inside of
# another VPN, while a command runs and two programs keep sending. One of them has bound its socket to
# the cable. Fails if the command does.
function packets_outside {
    local result device devices=""
    for device in far vpn-server; do
        if ip -n home link show "$device" > /dev/null 2>&1; then devices+="\"$device\", "; fi
    done
    ip netns exec home nft --file - <<END
table netdev outside
delete table netdev outside
table netdev outside {
    counter to-home { }
    chain arriving {
        type filter hook ingress devices = { ${devices%, } } priority 0;
        ip daddr 192.168.50.0/24 counter name to-home
        arp daddr ip 192.168.50.0/24 counter name to-home
    }
}
END
    ping -i 0.1 192.168.50.20 > /dev/null 2>&1 &
    ping -i 0.1 -I cable 192.168.50.20 > /dev/null 2>&1 &
    sleep 1
    try "$@" >&2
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

    start_while_running
    off_with_lockdown_mode
    ordinary_ends
    hangs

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

# Damages the settings. After that there is every file that Krtek saves settings in.
function damage_settings {
    local settings=/etc/krtek/settings.json
    systemctl stop krtek-daemon
    echo damaged > "$settings"
    systemctl start krtek-daemon
    expect "the daemon runs with damaged settings" within 30 is_running
    expect "the tunnel connects with the copy of them" within 30 is_connected
    expect "home answers" within 10 reaches_home
    expect "the damaged file is kept" grep damaged "$settings.damaged"
    expect "there are good settings and a copy again" within 10 cmp "$settings" "$settings.copy"
    expect "and room for a full disk" within 10 test -s "$settings.reserve/01"
}

# Only what was killed while it saved leaves these behind.
function interrupt_saving {
    local file
    for file in settings.json settings.json.copy settings.json.damaged device.json; do
        echo interrupted > "/etc/krtek/$file.new"
    done
    touch /etc/krtek/settings.json.forget
}

function has_no_files {
    [[ ! -e /etc/krtek && ! -e /var/cache/krtek && ! -e /var/log/krtek ]]
}

# The block for the startup of the system is a unit of its own, which these commands start as well.
function start_while_running {
    local pid
    pid=$(daemon_pid)
    systemctl start krtek-daemon
    systemctl enable --now krtek-daemon > /dev/null 2>&1
    systemctl disable krtek-daemon > /dev/null 2>&1
    systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "starting and enabling it again doesn't block the internet" \
        curl --fail --silent --output /dev/null --max-time 5 https://github.com
    expect "nor home" within 10 reaches_home
    expect "and it is still the same daemon" test "$(daemon_pid)" == "$pid"
}

function says_that_it_is_off {
    ! krtek status 2> "$state/said" && grep 'systemctl enable --now krtek-daemon' "$state/said"
}

# Lockdown mode goes on blocking then, so there has to be a reason for the user.
function off_with_lockdown_mode {
    systemctl stop krtek-daemon
    expect "the command line says that the service is off" says_that_it_is_off
    expect_not "and nothing of Lockdown mode" grep 'Lockdown mode' "$state/said"
    systemctl start krtek-daemon
    within 30 is_running
    krtek lockdown-mode set on > /dev/null
    systemctl stop krtek-daemon
    expect_not "Lockdown mode blocks the internet without the service" \
        curl --fail --silent --output /dev/null --max-time 5 https://github.com
    expect "the service is still said to be off" says_that_it_is_off
    expect "and that this can be the reason" grep 'krtek lockdown-mode set off' "$state/said"
    systemctl start krtek-daemon
    within 30 is_running
    krtek lockdown-mode set off > /dev/null
    expect "what it says to do unblocks the internet" within 10 \
        curl --fail --silent --output /dev/null --max-time 5 https://github.com
    expect "it connects as before" within 30 is_connected
}

# Every version of Krtek and every other program can change what the service leaves.
#
# leaves_tables_to_all <after what>
function leaves_tables_to_all {
    expect "$1: the block stays" nft list table inet krtek
    expect_not "$1: the internet is blocked" is_online
    expect "$1: they belong to nobody" test "$(owners)" == "flags none"
}

# These tests start it more often than systemd allows within 20 seconds.
function allow_starts {
    systemctl reset-failed krtek-daemon 2> /dev/null || true
}

function starts_again {
    allow_starts
    systemctl start krtek-daemon
    expect "$1: it runs again" within 30 is_running
}

# Each ordinary way to end the service, with the blocks in place.
function ordinary_ends {
    local kill_time
    krtek lockdown-mode set on > /dev/null
    expect "Lockdown mode blocks" within 10 sh -c '! curl --silent --max-time 2 https://github.com'
    if can_own; then
        expect "the tables belong to the service" test "$(owners)" == "flags owner,persist"
        nft flush ruleset
        expect "nobody else can remove them" sh -c \
            'nft list table inet krtek && nft list table inet krtek-private'
        expect_not "also not one by name" nft delete table inet krtek
        expect_not "and the internet stays blocked" is_online
    fi

    systemctl stop krtek-daemon
    leaves_tables_to_all "stopped"
    expect "stopped: reset-firewall works" /opt/Krtek/resources/krtek-setup reset-firewall
    expect "stopped: nothing is left of the firewall" has_no_tables
    expect "stopped: the internet works" within 10 is_online
    starts_again "after a stop"

    allow_starts
    expect "it can be updated in Lockdown mode" install_krtek
    expect "after an update: it runs" within 30 is_running
    expect_not "after an update: the internet is blocked" is_online

    systemctl disable --now krtek-daemon > /dev/null 2>&1
    leaves_tables_to_all "disabled"
    systemctl enable krtek-daemon > /dev/null 2>&1
    starts_again "after disabling"

    # Not an ordinary one: nobody has time to let go. systemd starts it again a second later.
    systemctl kill --signal=SIGKILL krtek-daemon
    kill_time=$SECONDS
    while [[ $SECONDS -lt $((kill_time + 4)) ]]; do
        if is_online; then fail "killed: the internet is blocked"; fi
    done
    pass "killed: the internet is blocked"
    expect "killed: it runs again" within 30 is_running
    if can_own; then
        expect "killed: the tables belong to the new one" test "$(owners)" == "flags owner,persist"
    fi

    krtek lockdown-mode set off > /dev/null
    krtek disconnect --wait > /dev/null
    expect_not "Mullvad and Lockdown mode are off: its table is gone" nft list table inet krtek
    expect "Mullvad and Lockdown mode are off: the internet works" within 10 is_online
    expect "it connects as before" within 30 is_connected
}

# Runs what the command line says, and nothing else.
function do_what_it_says {
    grep '^ *sudo ' "$state/said" | sed 's/^ *sudo //' > "$state/commands"
    expect "it names two commands" test "$(wc -l < "$state/commands")" == 2
    while read -r command; do
        # In the end, that of the last one.
        date +%s.%6N > "$state/command-time"
        # Without quotes, because it is more than one word.
        # shellcheck disable=SC2086
        expect "$command" $command
    done < "$state/commands"
}

function says_that_it_fails {
    ! krtek status 2> "$state/said" && grep "can't be started" "$state/said"
}

function startup_block_has_ended {
    [[ $(systemctl show --property ActiveState --value krtek-early-boot-blocking) != *activating ]]
}

# Known: each new start of the service also starts the block for the startup of the system. The first
# command doesn't wait for that one, so it can block everything after the second command has opened it.
function was_blocked_again {
    within 20 startup_block_has_ended
    journalctl --sync
    ! has_no_tables > /dev/null && journalctl --quiet --unit krtek-early-boot-blocking \
        --since "@$(cat "$state/command-time")" | grep 'Finished .*Krtek early boot' > /dev/null
}

# unstartable <how> <what the service does instead>
function unstartable {
    krtek lockdown-mode set on > /dev/null
    mkdir -p /etc/systemd/system/krtek-daemon.service.d
    printf '[Service]\nExecStart=\nExecStart=%s\n' "$2" \
        > /etc/systemd/system/krtek-daemon.service.d/test.conf
    systemctl daemon-reload
    systemctl kill --signal=SIGKILL krtek-daemon
    expect "$1: the command line says that it can't be started" within 60 says_that_it_fails
    expect_not "$1: the internet is blocked" is_online
    do_what_it_says
    if was_blocked_again; then
        known_fault "$1: the internet is blocked again after the commands"
        expect "$1: the last command once more" /opt/Krtek/resources/krtek-setup reset-firewall
    fi
    expect "$1: the internet works after that" within 10 is_online
    expect "$1: nothing is left of the firewall" has_no_tables
}

function repaired {
    rm -r /etc/systemd/system/krtek-daemon.service.d
    systemctl daemon-reload
    allow_starts
    systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "$1: it runs once that is repaired" within 30 is_running
    krtek lockdown-mode set off > /dev/null
}

function is_another_one {
    [[ "$(daemon_pid)" != 0 && "$(daemon_pid)" != "$1" ]] && is_running
}

# A service that hangs is noticed by systemd, and by the user before that.
function hangs {
    local pid result=0
    allow_starts
    krtek lockdown-mode set on > /dev/null
    pid=$(daemon_pid)
    systemctl kill --signal=SIGSTOP krtek-daemon
    # `timeout` itself ends with 124.
    timeout 40 krtek status > "$state/said" 2>&1 || result=$?
    expect "hanging: the command line doesn't wait for ever" test "$result" == 1
    expect "hanging: it says what to do" \
        grep "sudo systemctl restart krtek-daemon" "$state/said"
    expect_not "hanging: the internet is blocked" is_online
    expect "hanging: it is started again by itself" within 90 is_another_one "$pid"
    expect "hanging: because systemd has noticed it" sh -c \
        "journalctl --boot --no-pager --unit krtek-daemon | grep 'Watchdog timeout'"
    expect "hanging: it connects as before" within 30 is_connected
    expect_not "hanging: the internet is still blocked" is_online
    krtek lockdown-mode set off > /dev/null
    expect "hanging: the internet works after that" within 10 is_online
}

function broken_service {
    expect "the daemon runs" within 30 is_running
    unstartable "it ends at once" "/bin/false"
    repaired "it ends at once"
    unstartable "it ends after some seconds" "/bin/sh -c 'sleep 5; exit 1'"
}

function broken_service_after_reboot {
    expect "still online after a reboot" within 20 is_online
    expect "and nothing is left of the firewall" has_no_tables
    repaired "after a reboot"
}

function unblocked_again {
    expect "$1: the older version runs" within 30 is_running
    expect "$1: it connects" within 30 is_connected
    expect "$1: home answers" within 10 reaches_home
    expect_not "$1: Lockdown mode still blocks" is_online
    krtek lockdown-mode set off > /dev/null
    expect "$1: the internet works" within 10 is_online
    krtek lockdown-mode set on > /dev/null
}

function back_to_the_newer {
    local packets
    allow_starts
    packets=$(packets_outside install_krtek)
    [[ $packets == 0 ]] || fail "nothing gets out during the update, but $packets packets did"
    pass "nothing gets out during the update"
    expect "the newer version runs" within 30 is_running
    expect "it connects" within 30 is_connected
    expect_not "Lockdown mode still blocks" is_online
}

# The one case where it can't take over: the newer one was killed and has not run again.
function while_the_newer_hangs {
    local table
    systemctl kill --signal=SIGSTOP krtek-daemon
    expect "the older version can be installed while the newer one hangs" install_krtek "$1"
    expect "it runs" within 30 is_running
    krtek lockdown-mode set off > /dev/null
    if can_own; then
        expect_not "it blocks instead of leaking" is_online
        # As docs/architecture.md says.
        for table in krtek krtek-private krtek-private-dns; do
            nft delete table inet "$table" 2> /dev/null || true
        done
        expect "the tables can be deleted" test -z "$(nft list tables | grep -E 'krtek$')"
    fi
}

# Only with an older package, which can't replace a table that belongs to somebody.
function going_back {
    local older
    older=(/older/*)
    start_home
    install_krtek "${older[0]}" > /dev/null 2>&1
    systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "the older version runs" within 30 is_running
    krtek wireguard import - < /home-server/client.conf > /dev/null
    krtek wireguard on > /dev/null
    krtek lockdown-mode set on > /dev/null

    back_to_the_newer
    systemctl stop krtek-daemon
    leaves_tables_to_all "stopped"
    expect "the older version can be installed" install_krtek "${older[0]}"
    systemctl start krtek-daemon
    unblocked_again "after a stop"

    back_to_the_newer
    expect "the older version can be installed while the newer one runs" install_krtek "${older[0]}"
    unblocked_again "without a stop"

    back_to_the_newer
    if waits_for_ever "${older[0]}"; then
        echo "LEFT OUT: while the newer version hangs. The older package waits for its answer for ever."
        krtek lockdown-mode set off > /dev/null
    else
        while_the_newer_hangs "${older[0]}"
    fi
    expect "the internet works after that" within 10 is_online
    expect "it can be removed" remove_krtek
    expect "nothing is left" leaves_nothing
}

function blocked_the_startup {
    journalctl --boot --no-pager --unit krtek-early-boot-blocking | grep 'Applying firewall policy: Blocked'
}

function alone_after_reboot {
    local packets
    expect "the daemon runs after a reboot" within 30 is_running
    expect "the network was blocked until then" blocked_the_startup
    start_home
    expect "the tunnel connects by itself" within 60 is_connected
    expect "home answers" within 10 reaches_home
    damage_settings
    krtek lockdown-mode set on > /dev/null
    systemctl stop krtek-daemon
    interrupt_saving
    expect "it can be removed" remove_krtek
    expect "nothing is left" leaves_nothing
    case $distribution in
        debian)
            expect "its settings stay" test -s /etc/krtek/settings.json
            expect "they can be deleted" dpkg --purge krtek
            expect "every file is gone" has_no_files
            ;;
        fedora) expect "every file is gone" has_no_files ;;
        # Deletes no settings, and says where they are.
        arch) expect "its settings stay" test -s /etc/krtek/settings.json ;;
    esac
    # Which also shows that the counting above works.
    packets=$(packets_outside true)
    [[ $packets -gt 0 ]] || fail "the ranges are free again"
    pass "the ranges are free again"
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
}

function turn_on {
    expect "can be installed" install_krtek
    if [[ $distribution == arch ]]; then
        expect "the services are off after installing" is_off
        systemctl enable --now krtek-daemon > /dev/null 2>&1
    fi
    expect "the daemon runs" within 30 is_running
    expect "it is enabled" is_enabled
}

function connect_home {
    krtek wireguard import - < /home-server/client.conf > /dev/null
    krtek wireguard on > /dev/null
}

function forget_krtek {
    remove_krtek > /dev/null 2>&1
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
}

function reconnect_vpn {
    for _ in 1 2 3; do
        wg-quick-for-tests down vpn
        sleep 1
        wg-quick-for-tests up vpn
        sleep 2
    done
}

function kill_krtek {
    systemctl kill --signal=SIGKILL krtek-daemon
    sleep 3
}

function blocks_everything {
    krtek status | grep '^Blocked:' && ! vpn_works
}

# Beside any VPN that takes everything.
function beside_vpn {
    local packets
    start_home 203.0.113.22
    prepare_vpn
    expect "another VPN connects" wg-quick-for-tests up vpn
    expect "and works" within 10 vpn_works
    snapshot before
    turn_on
    snapshot started
    expect_same "the other VPN and the network are as before" before started

    connect_home
    expect "WireGuard connects through the other VPN" within 20 is_connected
    expect "home answers" within 10 reaches_home
    snapshot connected
    expect_same "the other VPN is still as before" before connected
    packets=$(packets_outside reconnect_vpn)
    [[ $packets == 0 ]] || fail "nothing for home gets out while the other VPN reconnects, but $packets packets did"
    pass "nothing for home gets out while the other VPN reconnects"
    expect "home answers again" within 30 reaches_home
    packets=$(packets_outside kill_krtek)
    [[ $packets == 0 ]] || fail "nothing for home gets out when Krtek is killed, but $packets packets did"
    pass "nothing for home gets out when Krtek is killed"
    expect "the other VPN works meanwhile" vpn_works
    expect "the daemon runs again" within 30 is_running

    # Without an account it can't connect, and blocks everything as long as it is on.
    krtek connect > /dev/null 2>&1 || true
    expect "Mullvad without an account blocks" within 10 blocks_everything
    expect "turning Mullvad off always works" krtek disconnect --wait
    expect "the other VPN works after that" within 10 vpn_works
    snapshot disconnected
    expect_same "and nothing is left of it" before disconnected

    forget_krtek
    snapshot removed
    expect_same "removing Krtek changes nothing" before removed
    expect "the other VPN still works" vpn_works
    wg-quick-for-tests down vpn > /dev/null 2>&1
}

function is_offline {
    ! curl --silent --output /dev/null --max-time 5 https://github.com
}

function beside_mullvad {
    # Mullvad VPN lets private addresses pass while local network sharing is on.
    start_home 192.168.77.22
    ip address add 192.168.77.1/24 dev cable
    ip -n home address add 192.168.77.22/24 dev far
    install_mullvad
    expect "Mullvad VPN blocks the internet in Lockdown mode" is_offline
    snapshot before
    turn_on
    snapshot started
    expect_same "Mullvad VPN and the network are as before" before started
    expect "can be updated" install_krtek
    expect "the daemon runs after an update" within 30 is_running
    snapshot updated
    expect_same "an update changes nothing" before updated

    connect_home
    expect "WireGuard connects beside Mullvad VPN" within 20 is_connected
    expect "home answers" within 10 reaches_home
    expect "the internet is still blocked" is_offline
    snapshot connected
    expect_same "Mullvad VPN is still as before" before connected
}

function beside_mullvad_after_reboot {
    local file
    expect "Mullvad VPN runs after a reboot" within 30 nft list table inet mullvad
    expect "it answers" within 20 mullvad status
    expect "Krtek runs as well" within 30 is_running
    snapshot rebooted
    for file in firewall rules-4 rules-6; do
        expect_same "Mullvad VPN has the same $file as without Krtek" "before/$file" "rebooted/$file"
    done
    expect "the internet is still blocked" is_offline
    forget_krtek
    snapshot removed
    expect_same "removing Krtek changes nothing" rebooted removed
    expect "Mullvad VPN still blocks the internet" is_offline
}

# The app, as a user with a session bus and folders of their own.
function as_tester {
    install --directory --owner tester --mode 700 /run/tester
    runuser --user tester -- env --chdir /home/tester HOME=/home/tester XDG_RUNTIME_DIR=/run/tester LC_ALL=C.UTF-8 \
        QT_FORCE_STDERR_LOGGING=1 "QT_MESSAGE_PATTERN=[%{category}] %{message}" \
        dbus-run-session -- "$@"
}

function app_is_running {
    pgrep --exact krtek-gui
}

function app_is_gone {
    ! app_is_running
}

# From the start to the first picture, without a screen.
function app_opens {
    as_tester env QT_QPA_PLATFORM=offscreen timeout 60 "$@" --quit-after-load > "$state/app" 2>&1 \
        || { cat "$state/app"; return 1; }
    cat "$state/app"
    # What Qt says about QML has a category of it, or names a line.
    ! grep --extended-regexp '\[(qml|js|qt\.qml|qt\.quick)[].]|(file|qrc):[^ ]*:[0-9]+: |[Cc]ould not (find|load)|not installed' "$state/app"
}

function install_on_bare_system {
    case $distribution in
        debian) apt-get install --yes --no-install-recommends "${package[0]}" ;;
        fedora) dnf install --assumeyes --setopt install_weak_deps=False "${package[0]}" ;;
        arch) pacman --upgrade --noconfirm "${package[0]}" ;;
    esac
}

function package_files {
    case $distribution in
        debian) dpkg --listfiles krtek ;;
        fedora) rpm --query --list krtek ;;
        arch) pacman --query --list --quiet krtek-bin ;;
    esac
}

function has_packages_for_developers {
    case $distribution in
        debian) dpkg-query --show --showformat '${Package}\n' | grep -E '^(lib.*|qt6.*)-dev(-tools)?$|^(gcc|g\+\+|cmake)$' ;;
        fedora) rpm --query --all --queryformat '%{NAME}\n' | grep -E -- '-devel$|^(gcc|gcc-c\+\+|cmake)$' ;;
        # Arch has headers and libraries in one package.
        arch) pacman --query --quiet | grep -E '^(gcc|cmake|ninja|base-devel)$' ;;
    esac
}

# Of the package, and of what Qt loads by itself for the two kinds of desktops.
function libraries_are_there {
    local file plugins missing=0 plugin
    plugins=$(find /usr/lib /usr/lib64 -path '*/platforms/libqxcb.so' -printf '%h\n' | sed -n 1p)
    [[ -n $plugins ]] || { echo "No plugin for X11"; return 1; }
    for plugin in "$plugins"/libqxcb.so "$plugins"/libqwayland*.so "$plugins"/../imageformats/libq{svg,webp,jpeg}.so; do
        [[ -e $plugin ]] || { echo "Missing: $plugin"; missing=1; }
    done
    while read -r file; do
        if ldd "$file" 2> /dev/null | grep 'not found'; then echo "in $file"; missing=1; fi
    done < <(package_files | grep -E '^/(usr/bin|opt)/'; ls "$plugins"/libq{xcb,wayland*}.so "$plugins"/../imageformats/*.so)
    return "$missing"
}

function files_are_in_order {
    local file wrong=0
    while read -r file; do
        [[ $file != /usr/local/* ]] || { echo "In /usr/local: $file"; wrong=1; }
        [[ $(stat --format %U:%G "$file") == root:root ]] || { echo "Of others: $file"; wrong=1; }
        [[ -L $file || -z $(find "$file" -maxdepth 0 -perm /022) ]] || { echo "Others can write: $file"; wrong=1; }
    done < <(package_files | sed 's|/$||' | grep .)
    return "$wrong"
}

# What the app starts, reads or tells the user to run. named-by-app.py has found it in the app's code.
function names_are_true {
    local kind name wrong=0
    package_files > "$state/files"
    while read -r kind name; do
        case $kind in
            file) grep --quiet --line-regexp --fixed-strings "$name" "$state/files" ;;
            krtek) grep --quiet --line-regexp --fixed-strings "/usr/bin/$name" "$state/files" ;;
            unit) grep --quiet --line-regexp --fixed-strings "/usr/lib/systemd/system/$name" "$state/files" ;;
            socket) [[ -S $name ]] ;;
            system)
                case $name in
                    # The user has it, or runs the commands as root.
                    sudo) ;;
                    # Of the desktop. The app goes on without them.
                    gsettings | xdg-open) ;;
                    *) command -v "$name" ;;
                esac
                ;;
            *) false ;;
        esac || { echo "Missing: $kind $name"; wrong=1; }
    done < /named-by-app
    return "$wrong"
}

# Every page of the app in the scenes of a stand-in for the service, by the program that takes its
# pictures. It has the same code as the app, and finds only what the package has brought to this system.
function pages_open {
    mkdir -p /var/tmp/pages/pictures
    env TMPDIR=/var/tmp/pages QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
        LD_LIBRARY_PATH=/pages "$(cat /pages/repository)/desktop/qt/tests/test-env" \
        /pages/krtek-pictures /var/tmp/pages/pictures
}

function bare {
    [[ $distribution != debian ]] || apt-get update > /dev/null
    expect "a bare system can install it" install_on_bare_system
    expect_not "nothing for developers comes with it" has_packages_for_developers
    expect "all libraries and plugins are there" libraries_are_there
    expect "the app opens" app_opens krtek-gui
    expect "the files are where they belong" files_are_in_order
    [[ $distribution != arch ]] || systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "the service runs" within 30 is_running
    expect "all $(wc -l < /named-by-app) names in the app's code are there" names_are_true
    if [[ -e /pages/krtek-pictures ]]; then
        case $distribution in
            debian) install_from_distribution libprotobuf-dev protobuf-compiler python3-grpcio python3-protobuf ;;
            fedora) install_from_distribution protobuf-compiler protobuf-devel python3-grpcio python3-protobuf ;;
            arch) install_from_distribution protobuf python-grpcio python-protobuf ;;
        esac > /dev/null 2>&1
        expect "all pages open" pages_open
        find /var/tmp/pages/pictures -name '*.png' | wc -l
    fi
}

function install_for_electron_app {
    install_what_it_needs "${electron_package[0]}"
    case $distribution in
        # That package names nothing that it needs.
        debian) install_from_distribution libasound2t64 libgbm1 libgtk-3-0t64 libnss3 libxss1 xvfb ;;
        fedora) install_from_distribution alsa-lib gtk3 mesa-libgbm nss xorg-x11-server-Xvfb ;;
        arch) install_from_distribution mesa xorg-server-xvfb ;;
    esac
}

function electron_app_has_caches {
    app_is_running && [[ -d $tester_config/Krtek/GPUCache && -d "$tester_config/Krtek/Local Storage" ]]
}

function start_electron_app {
    Xvfb :7 -screen 0 1280x800x24 > /dev/null 2>&1 &
    sleep 1
    as_tester env DISPLAY=:7 "/opt/Krtek/$app_id" --no-sandbox --disable-gpu > "$state/electron" 2>&1 &
    within 60 electron_app_has_caches || { cat "$state/electron" >&2; return 1; }
    sleep 3
    app_is_running
}

function start_app {
    as_tester env QT_QPA_PLATFORM=offscreen krtek-gui > "$state/app" 2>&1 &
    within 20 app_is_running
    sleep 3
    # It can have ended by itself meanwhile.
    app_is_running
}

function services_state {
    systemctl is-enabled krtek-daemon krtek-early-boot-blocking || true
}

function nothing_of_electron_is_left {
    ! find /opt/Krtek -mindepth 1 -maxdepth 1 -not -name resources | grep . \
        && ! find /opt/Krtek/resources -name '*asar*' -o -name '*apparmor*' | grep . \
        && [[ ! -e /etc/apparmor.d/krtek ]]
}

# Everything that the user has chosen in the app.
function chosen_in_app {
    python3 -c '
import json, sys
settings = json.load(open(sys.argv[1]))
settings.pop("changelogDisplayedForVersion", None)
print(json.dumps(settings, sort_keys=True))' "$tester_config/Krtek/gui_settings.json"
}

function caches_are_gone {
    ! find "$tester_config/Krtek" -mindepth 1 -type d -not -name logs | grep .
}

function purge_krtek {
    case $distribution in
        debian) dpkg --purge krtek ;;
        *) remove_krtek ;;
    esac
}

# What the system itself keeps about packages is not Krtek's.
function finds_files {
    find / -xdev \( -path /proc -o -path /sys -o -path /test -o -path /pages -o -path "$state" \
        -o -path /package -o -path /electron-package -o -path /var/log/journal -o -path /run/tester \) -prune \
        -o -iname '*krtek*' -print | grep .
}

function from_electron {
    local packets link=$tester_config/autostart/$app_id.desktop
    expect "what the old app needs is there" install_for_electron_app
    # A system on which that package installs its profile.
    mkdir -p /etc/apparmor.d/abi
    touch /etc/apparmor.d/abi/4.0
    expect "the package with the Electron app can be installed" install_file "${electron_package[0]}"
    [[ $distribution == arch ]] || expect "it has installed its profile" test -e /etc/apparmor.d/krtek
    [[ $distribution != arch ]] || systemctl enable --now krtek-daemon > /dev/null 2>&1
    within 30 is_running
    start_home
    connect_home
    expect "its tunnel connects" within 20 is_connected
    install --directory --owner tester "$tester_config" "$tester_config/autostart" "$tester_config/Krtek"
    runuser --user tester -- ln -s "/usr/share/applications/$app_id.desktop" "$link"
    echo '{"preferredLocale": "de", "autoConnect": true, "enableSystemNotifications": false, "monochromaticIcon": true, "startMinimized": false, "unpinnedWindow": true, "browsedForSplitTunnelingApplications": ["/usr/bin/true"], "changelogDisplayedForVersion": "", "updateDismissedForVersion": "", "animateMap": false}' \
        | runuser --user tester -- tee "$tester_config/Krtek/gui_settings.json" > /dev/null
    expect "the Electron app runs" start_electron_app
    ls "$tester_config/Krtek"

    services_state > "$state/services"
    cp /etc/krtek/settings.json "$state/settings.json"
    chosen_in_app > "$state/chosen"
    packets=$(packets_outside install_krtek)
    [[ $packets == 0 ]] || fail "nothing gets out during the update, but $packets packets did"
    pass "nothing gets out during the update"
    expect "the old app has ended, and no new one was started" app_is_gone
    expect "nothing of Electron is left" nothing_of_electron_is_left
    expect "the services are as before" diff "$state/services" <(services_state)
    expect "the daemon runs" within 30 is_running
    expect "the settings of the service are the same" cmp /etc/krtek/settings.json "$state/settings.json"
    expect "the tunnel connects again" within 20 is_connected
    expect "the settings of the app are the same" diff "$state/chosen" <(chosen_in_app)

    # As the desktop does it when the user logs in.
    # shellcheck disable=SC2046 # The command can have arguments.
    expect "the link for the start with the system opens the new app" app_opens $(sed -n 's/^Exec=//p' "$link")
    expect "the caches of the Electron app are gone" caches_are_gone
    expect "the app has kept its settings" diff "$state/chosen" <(chosen_in_app)

    expect "the new app runs" start_app
    expect "can be updated" install_krtek
    expect "the app has ended, and was not started again" app_is_gone
    expect "the daemon runs after that" within 30 is_running
    expect "the app runs again" start_app
    expect "can be removed" remove_krtek
    expect "the app has ended with it" app_is_gone
    expect "nothing is left of the service" leaves_nothing
    if [[ $distribution != fedora ]]; then
        expect "the settings of the service stay" test -e /etc/krtek/settings.json
        expect "the settings of the app stay" diff "$state/chosen" <(chosen_in_app)
    fi
    [[ $distribution != debian ]] || expect "can be purged" purge_krtek
    if [[ $distribution != arch ]]; then expect_not "no file is left" finds_files; fi
}

# shellcheck source=split-dns.sh
source /test/split-dns.sh
# shellcheck source=network-manager.sh
source /test/network-manager.sh
# shellcheck source=network-manager-entries.sh
source /test/network-manager-entries.sh

"$2"
