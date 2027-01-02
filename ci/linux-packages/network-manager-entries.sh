# shellcheck shell=bash
# Krtek's entries in the menus of NetworkManager, with the real NetworkManager. A part of check.sh.
#
# After each case: is Krtek on, and what does the entry say? Krtek may only go off when somebody has pressed
# "Disconnect", so the orders from a menu are counted, too.

unit=krtek-network-manager
entry="Krtek: WireGuard"
mullvad_entry="Krtek: Mullvad"

# Of both connections: on or off for each tunnel, and the state of Mullvad.
function connections {
    timeout 10 krtek status --json connections | python3 -c '
import json, sys
line = json.load(sys.stdin)
for tunnel in line["tunnels"]:
    print("wireguard", "on" if tunnel["enabled"] else "off")
print("mullvad", line["mullvad"]["state"])'
}

function wireguard_is {
    connections | grep --line-regexp "wireguard $1"
}

function mullvad_is {
    connections | grep --line-regexp "mullvad $1"
}

# What every menu gets: activated, activating, off or missing.
function entry_state {
    local name=$1 line
    while read -r line; do
        if [[ $line == "$name:"* ]]; then
            line=${line#"$name:"}
            echo "${line:-off}"
            return
        fi
    done < <(nmcli --terse --escape no --fields NAME,STATE connection show)
    echo missing
}

function entry_is {
    [[ $(entry_state "$1") == "$2" ]]
}

function no_entries {
    ! nmcli --terse --escape no --fields NAME connection show | grep '^Krtek'
}

function no_program {
    ! pgrep --full 'krtek network-manager'
}

function both_on {
    wireguard_is on && entry_is "$entry" activated
}

function both_off {
    wireguard_is off && entry_is "$entry" off
}

# How often somebody has switched Krtek in a menu since the last start of the computer.
function orders {
    journalctl --boot --no-pager --output cat --unit "$unit" | grep --count "^Switched $1 in a menu" || true
}

function all_orders {
    echo "off $(orders off), on $(orders on)"
}

function main_pid {
    systemctl show --property MainPID --value "$1"
}

# switched <what> <both_on|both_off> <orders to switch off> <orders to switch on> <command...>
function switched {
    local what=$1 agreed=$2 off on result
    off=$(($(orders off) + $3))
    on=$(($(orders on) + $4))
    shift 4
    try "$@" > "$state/output" 2>&1
    [[ $result == 0 ]] || { cat "$state/output" >&2; fail "$what"; }
    expect "$what: the entry and Krtek agree" within 20 "$agreed"
    # A wrong order would come after that.
    sleep 1
    expect "$what: and that stays" "$agreed"
    expect "$what: with the right orders" test "$(all_orders)" == "off $off, on $on"
}

# stays_on <what> <command...>: nobody has pressed anything.
function stays_on {
    local what=$1
    shift
    switched "$what" both_on 0 0 "$@"
}

function turn_on_in_krtek {
    krtek wireguard on > /dev/null
    expect "on for the next case" within 20 both_on
    sleep 1
}

function turn_off_in_krtek {
    krtek wireguard off > /dev/null
    expect "off for the next case" within 20 both_off
    sleep 1
}

# Two networks with a default route, which an entry needs. The container's own one isn't NetworkManager's,
# and its route comes first.
function add_networks {
    nmcli connection modify of-user ipv4.gateway 10.66.0.254 ipv4.route-metric 20000
    nmcli connection up of-user
    nmcli connection add type dummy ifname of-user con-name same-card autoconnect no ipv6.method disabled \
        ipv4.method manual ipv4.addresses 10.66.0.2/24 ipv4.gateway 10.66.0.254 ipv4.route-metric 20000
    nmcli connection add type ethernet ifname lan con-name lan autoconnect no ipv6.method disabled \
        ipv4.method manual ipv4.addresses 10.67.0.1/24 ipv4.gateway 10.67.0.254 ipv4.route-metric 10000
    add_lan
}

function add_lan {
    ip link add lan type veth peer name lan-far netns home
    ip -n home link set lan-far up
    ip link set lan up
    within 10 nmcli connection up lan
}

function remove_networks {
    nmcli connection delete same-card lan
    ip link delete lan 2> /dev/null || true
}

function unplug {
    ip -n home link set lan-far down
    within 20 not_activated lan
    ip -n home link set lan-far up
    within 20 nmcli connection up lan
}

function not_activated {
    ! is_activated "$1"
}

function unplug_card {
    ip link delete lan
    within 20 not_activated lan
}

function networking_off_and_on {
    nmcli networking off
    # The entry itself may stay.
    within 20 not_activated of-user
    nmcli networking on
}

function sleep_and_wake_up {
    systemctl mask --now systemd-logind
    timeout 60 python3 /test/fake-logind.py 5
    systemctl unmask systemd-logind
    systemctl start systemd-logind
    # That it has really slept.
    journalctl --boot --no-pager --unit NetworkManager | grep 'sleep requested (sleeping: no  enabled: yes)'
}

function kill_network_manager {
    systemctl kill --signal=SIGKILL NetworkManager
    within 20 systemctl is-active NetworkManager
}

function freeze_network_manager {
    systemctl kill --signal=SIGSTOP NetworkManager
    "$@"
    systemctl kill --signal=SIGCONT NetworkManager
}

function off_and_on_again {
    krtek wireguard off
    sleep 2
    krtek wireguard on
    sleep 2
}

function on_and_off_again {
    krtek wireguard on
    sleep 2
    krtek wireguard off
}

function kill_entries {
    systemctl kill --signal=SIGKILL "$unit"
}

function kill_entries_and_turn_off {
    kill_entries
    krtek wireguard off
}

function is_other_process {
    [[ $(main_pid "$1") != 0 && $(main_pid "$1") != "$2" ]]
}

function hang_entries {
    local pid
    pid=$(main_pid "$unit")
    systemctl kill --signal=SIGSTOP "$unit"
    within 90 is_other_process "$unit" "$pid"
}

function disconnect_while_entries_hang {
    systemctl kill --signal=SIGSTOP "$unit"
    nmcli --wait 2 connection down "$entry" || true
    wireguard_is on
    systemctl kill --signal=SIGCONT "$unit"
}

# In a session of a user in front of the computer, which ends with the command.
function as_user {
    systemd-run --quiet --wait --pipe --property User=somebody --property PAMName=krtek-test \
        --setenv XDG_SEAT=seat0 --setenv XDG_SESSION_CLASS=user --setenv XDG_SESSION_TYPE=wayland "$@"
}

# nmcli ends with 0 then.
function refuses_user_far_away {
    runuser --user somebody -- nmcli --wait 5 connection down "$entry" 2>&1 | grep 'Not authorized'
}

function save_to_disk {
    # Or the file can be gone before anybody has looked.
    systemctl kill --signal=SIGSTOP "$unit"
    nmcli connection modify "$entry" ipv4.dns 9.9.9.9 ipv4.ignore-auto-dns no
    ls /etc/NetworkManager/system-connections/Krtek*
    systemctl kill --signal=SIGCONT "$unit"
}

function is_only_in_memory {
    ! ls /etc/NetworkManager/system-connections/Krtek* \
        && [[ -z $(nmcli --get-values ipv4.dns connection show "$entry") ]]
}

# What a program could say that wants to look like NetworkManager.
function pretend {
    local path number plugin=org.freedesktop.NetworkManager.VPN.Plugin
    path=$(nmcli --get-values GENERAL.DBUS-PATH connection show "$entry" | head -1)
    number=${path##*/}
    "$@" busctl emit "$path" org.freedesktop.NetworkManager.Connection.Active StateChanged uu 3 2 || true
    ! "$@" busctl call "org.freedesktop.NetworkManager.krtek.Connection_$number" \
        "/${plugin//.//}" "$plugin" Disconnect
}

# The entry as a whole: also with another number it would be a new one.
function entry_and_program {
    nmcli --terse --fields NAME,UUID,DBUS-PATH,ACTIVE-PATH,STATE connection show --active | grep '^Krtek'
    main_pid "$unit"
}

# keeps_entry <what> <command that restarts the service...>
function keeps_entry {
    local what=$1
    shift
    allow_starts
    entry_and_program > "$state/entry-before"
    "$@" > /dev/null 2>&1
    expect "$what: the daemon runs again" within 90 is_running
    # It is asked again every three seconds.
    sleep 4
    entry_and_program > "$state/entry-after"
    expect_same "$what: the entry has never gone" entry-before entry-after
    expect "$what: and Krtek is on" both_on
}

function kill_daemon {
    local pid
    pid=$(daemon_pid)
    systemctl kill --signal="$1" krtek-daemon
    within 90 is_other_process krtek-daemon "$pid"
}

function entries_have_ended {
    [[ $(systemctl is-active "$unit") == inactive ]] && no_entries
}

# GNOME waits for ever for the answer of a program that isn't there.
function answers_gnome {
    "$(sed -n 's/^auth-dialog=//p' /usr/lib/NetworkManager/VPN/krtek.name)" < /dev/null
}

# Without Connectivity, and State that depends on it. NetworkManager looks by itself whether the internet
# is there, and finds something else from one moment to the next.
function everything_around {
    snapshot "$1"
    {
        for property in Metered PrimaryConnection GlobalDnsConfiguration; do
            busctl get-property org.freedesktop.NetworkManager /org/freedesktop/NetworkManager \
                org.freedesktop.NetworkManager "$property"
        done
        busctl get-property org.freedesktop.NetworkManager /org/freedesktop/NetworkManager/DnsManager \
            org.freedesktop.NetworkManager.DnsManager Configuration
        nmcli --terse --fields DEVICE,TYPE,STATE,CONNECTION device
    } > "$state/$1/network-manager"
}

function switching {
    expect "on and off: an entry for WireGuard, and it is off" within 20 both_off
    expect "but none for Mullvad without a login" entry_is "$mullvad_entry" missing
    expect "GNOME's settings get an answer about passwords" answers_gnome
    switched "connected in the menu" both_on 0 1 nmcli connection up "$entry"
    expect "WireGuard connects" within 20 is_connected
    switched "disconnected in the menu" both_off 1 0 nmcli connection down "$entry"
    switched "switched on in Krtek" both_on 0 0 krtek wireguard on
    switched "switched off in Krtek" both_off 0 0 krtek wireguard off
    turn_on_in_krtek
    everything_around with-entry
    systemctl stop "$unit"
    expect "the entries end with their program" entries_have_ended
    expect "but not Krtek" wireguard_is on
    everything_around without-entry
    expect_same "NetworkManager gets no address, route, DNS server or interface" without-entry with-entry
    stays_on "the program starts again" systemctl start "$unit"
}

function networks_come_and_go {
    stays_on "the cable is pulled out and put back" unplug
    stays_on "another network" nmcli connection down lan
    stays_on "another connection on the same card" nmcli connection up same-card
    nmcli connection up of-user > /dev/null
    nmcli connection up lan > /dev/null
    # So that the entry depends on this one.
    stays_on "the program starts again" systemctl restart "$unit"
    stays_on "the card is pulled out" unplug_card
    stays_on "networking off and on" networking_off_and_on
    stays_on "sleep" sleep_and_wake_up
}

function network_manager_comes_and_goes {
    stays_on "NetworkManager restarts" systemctl restart NetworkManager
    stays_on "NetworkManager is killed" kill_network_manager
    stays_on "NetworkManager hangs" freeze_network_manager sleep 20
    stays_on "NetworkManager hangs while Krtek goes off and on" freeze_network_manager off_and_on_again
    turn_off_in_krtek
    switched "NetworkManager hangs while Krtek goes on and off" both_off 0 0 freeze_network_manager on_and_off_again
    turn_on_in_krtek
}

function program_comes_and_goes {
    stays_on "the program is killed" kill_entries
    switched "the program is killed, and Krtek goes off meanwhile" both_off 0 0 kill_entries_and_turn_off
    turn_on_in_krtek
    stays_on "the program hangs, and systemd starts it again" hang_entries
    switched "disconnected while the program hangs" both_off 1 0 disconnect_while_entries_hang
    turn_on_in_krtek
}

function entries_are_changed {
    stays_on "the entry is deleted" nmcli connection delete "$entry"
    stays_on "the entry is renamed" nmcli connection modify "$entry" connection.id Renamed
    expect "the other name is gone" entry_is Renamed missing
    stays_on "the entry is changed and saved to the disk" save_to_disk
    expect "no copy and no DNS server is left of that" within 10 is_only_in_memory
    nmcli connection clone "$entry" Copied > /dev/null
    expect "a copy of the entry goes" within 10 entry_is Copied missing
}

function users {
    useradd --create-home somebody 2> /dev/null || true
    printf 'account required pam_permit.so\nsession required pam_systemd.so\n' > /etc/pam.d/krtek-test
    systemctl start systemd-logind polkit
    switched "a user disconnects, and logs out" both_off 1 0 as_user nmcli --wait 10 connection down "$entry"
    switched "a user connects, and logs out" both_on 0 1 as_user nmcli --wait 10 connection up "$entry"
    nmcli connection modify "$entry" connection.permissions user:somebody
    expect "an entry that one user took is for all again" within 10 \
        sh -c "[ -z \"\$(nmcli --get-values connection.permissions connection show '$entry')\" ]"
    stays_on "a user who isn't in front of the computer may not" refuses_user_far_away
    stays_on "a user can't play NetworkManager" pretend runuser --user somebody --
    stays_on "nor can another program of root" pretend env
}

function service_comes_and_goes {
    local packages_pid
    keeps_entry "the service restarts" systemctl restart krtek-daemon
    keeps_entry "the service is killed" kill_daemon SIGKILL
    keeps_entry "the service ends" kill_daemon SIGTERM
    keeps_entry "the service hangs, and systemd starts it again" kill_daemon SIGSTOP
    switched "disconnected while the service restarts" both_off 1 0 sh -c \
        "systemctl restart --no-block krtek-daemon; nmcli connection down '$entry'"
    turn_on_in_krtek
    allow_starts
    systemctl stop krtek-daemon
    expect "the service is stopped: the entries go" within 10 entries_have_ended
    expect_not "and no unit has failed" sh -c "systemctl --failed --no-legend | grep krtek"
    stays_on "it is started again" systemctl start krtek-daemon
    kill_entries
    expect "another program takes the entries over" within 20 both_on
    systemctl stop krtek-daemon
    expect "and deletes those, too" within 10 entries_have_ended
    systemctl start krtek-daemon
    expect "the daemon runs" within 30 is_running

    packages_pid=$(main_pid "$unit")
    stays_on "an update" install_krtek
    expect "with the program of the new package" is_other_process "$unit" "$packages_pid"
}

# Without an account it can't connect, and blocks everything as long as it is on.
function mullvad_without_login {
    krtek connect > /dev/null 2>&1 || true
    expect "Mullvad blocks without a login, and has an entry then" within 20 entry_is "$mullvad_entry" activated
    expect "Mullvad: disconnected in the menu" nmcli connection down "$mullvad_entry"
    expect "Mullvad: it is off" within 10 mullvad_is disconnected
    expect "Mullvad: the entry goes" within 10 entry_is "$mullvad_entry" missing
    krtek lockdown-mode set on > /dev/null
    expect "Lockdown mode alone is no entry" entry_is "$mullvad_entry" missing
    krtek connect > /dev/null 2>&1 || true
    expect "Mullvad with Lockdown mode has one" within 20 entry_is "$mullvad_entry" activated
    expect "Mullvad with Lockdown mode: disconnected in the menu" nmcli connection down "$mullvad_entry"
    expect "Mullvad with Lockdown mode: it is off" within 10 mullvad_is disconnected
    expect "Lockdown mode is still on" sh -c "krtek lockdown-mode get | grep --ignore-case ' on'"
    krtek lockdown-mode set off > /dev/null
    expect "WireGuard is as before" both_on
}

function has_no_rights {
    local pid
    pid=$(main_pid "$unit")
    grep --line-regexp --perl-regexp 'CapEff:\t0+' "/proc/$pid/status" \
        && [[ $(nsenter --target "$pid" --net ip -oneline link | wc -l) == 1 ]] \
        && test -s /etc/krtek/settings.json \
        && ! nsenter --target "$pid" --mount test -s /etc/krtek/settings.json
}

# Only a group may use the service. A menu would be a way around that.
function for_a_group {
    local folder=/etc/systemd/system/krtek-daemon.service.d
    groupadd --force krtek-users
    mkdir -p "$folder"
    printf '[Service]\nEnvironment=KRTEK_MANAGEMENT_SOCKET_GROUP=krtek-users\n' > "$folder/group.conf"
    systemctl daemon-reload
    # A click before the program knows.
    systemctl kill --signal=SIGSTOP "$unit"
    systemctl restart krtek-daemon
    nmcli --wait 2 connection down "$entry" > /dev/null 2>&1 || true
    within 30 is_running
    systemctl kill --signal=SIGCONT "$unit"
    expect "only a group may use Krtek: no entries" within 20 no_entries
    expect "and it was not switched off in a menu" wireguard_is on
    expect "but the program runs" systemctl is-active "$unit"
    rm -r "$folder"
    systemctl daemon-reload
    stays_on "everybody may again" systemctl restart krtek-daemon
}

function masked {
    systemctl mask --now "$unit" > /dev/null 2>&1
    expect "masked: no entries" no_entries
    allow_starts
    systemctl restart krtek-daemon
    expect "masked: Krtek runs without it" within 30 is_running
    expect_not "masked: it doesn't start" systemctl is-active "$unit"
    systemctl unmask "$unit" > /dev/null 2>&1
    allow_starts
    stays_on "unmasked" systemctl restart krtek-daemon
}

function without_network_manager {
    local program
    systemctl stop NetworkManager
    allow_starts
    systemctl restart krtek-daemon
    expect "NetworkManager is off: Krtek runs" within 30 is_running
    expect "NetworkManager is off: the program waits" systemctl is-active "$unit"
    sleep 3
    expect_not "NetworkManager is off: and doesn't start it" systemctl is-active NetworkManager
    stays_on "NetworkManager starts later" systemctl start NetworkManager

    systemctl stop krtek-daemon NetworkManager
    program=$(realpath "$(command -v NetworkManager)")
    mv "$program" "$program.away"
    allow_starts
    systemctl start krtek-daemon
    expect "without NetworkManager: Krtek runs" within 30 is_running
    expect "without NetworkManager: no process" no_program
    expect_not "without NetworkManager: no failed unit" systemctl is-failed "$unit"
    mv "$program.away" "$program"
    systemctl start NetworkManager
    stays_on "it is installed later, and Krtek restarts" systemctl restart krtek-daemon
}

# SELinux does nothing in a container, so this asks Fedora's rules. Both directions, for calls and answers.
function allowed_by_selinux {
    local rules service=unconfined_service_t
    rules=(/etc/selinux/targeted/policy/policy.*)
    sesearch --allow --source NetworkManager_t --target "$service" --class dbus --perm send_msg "${rules[0]}" \
        | grep send_msg
    sesearch --allow --source "$service" --target NetworkManager_t --class dbus --perm send_msg "${rules[0]}" \
        | grep send_msg
    # Which the program runs as, because systemd starts a file with this label.
    matchpathcon -n /usr/bin/krtek | grep ':bin_t:'
    sesearch --type_trans --source init_t --target bin_t --class process "${rules[0]}" | grep "$service"
}

function log_has_names {
    journalctl --boot --no-pager --output cat --unit "$unit" \
        | grep -E 'of-user|same-card|lan|somebody|198\.51\.|192\.168\.|WireGuard'
}

function entries_in_menus {
    expect "NetworkManager runs" start_network_manager
    start_home
    expect "with two networks" add_networks
    expect "Krtek can be installed" install_krtek
    [[ $distribution != arch ]] || systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "the daemon runs" within 30 is_running
    krtek wireguard import - < /home-server/client.conf > /dev/null

    switching
    networks_come_and_go
    network_manager_comes_and_goes
    program_comes_and_goes
    entries_are_changed
    users
    service_comes_and_goes
    mullvad_without_login
    expect "the program has no capability, no network, and can't read keys" has_no_rights
    for_a_group
    masked
    without_network_manager
    [[ $distribution != fedora ]] || expect "SELinux allows it" allowed_by_selinux
    expect_not "the log has names of networks, tunnels or users" log_has_names

    expect "Krtek can be removed while an entry is on" remove_krtek
    expect "no entry is left" no_entries
    expect "nothing is left" leaves_nothing
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
    remove_networks > /dev/null 2>&1
    expect "NetworkManager is off again" stop_network_manager
}

# Only with an older package, which has no entries.
function entries_after_update {
    local older
    older=(/older/*)
    expect "NetworkManager runs" start_network_manager
    start_home
    expect "with two networks" add_networks
    install_krtek "${older[0]}" > /dev/null 2>&1
    systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "the older version runs" within 30 is_running
    connect_home
    expect "it connects" within 20 is_connected
    expect "it has no entries" no_entries
    expect "the newer version can be installed" install_krtek
    expect "the entry is there, and on" within 30 both_on
    expect "nobody has switched anything" test "$(all_orders)" == "off 0, on 0"
    switched "disconnected in the menu" both_off 1 0 nmcli connection down "$entry"
    switched "connected in the menu" both_on 0 1 nmcli connection up "$entry"
    expect "the older version can be installed again" install_krtek "${older[0]}"
    expect "it runs" within 30 is_running
    expect "without entries" no_entries
    expect "and without their program" no_program
    expect "WireGuard is still on" within 20 is_connected
    forget_krtek
    remove_networks > /dev/null 2>&1
    expect "NetworkManager is off again" stop_network_manager
}
