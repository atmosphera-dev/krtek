# shellcheck shell=bash
# NetworkManager and systemd-networkd leave Krtek's tunnels alone, from the moment on that the package is
# installed. A part of check.sh.

# Of a user, who has a connection as well.
user_settings=/etc/NetworkManager/conf.d/zz-user.conf

function device_state {
    nmcli --terse --fields DEVICE,STATE device | sed -n "s/^$1://p"
}

function is_listed {
    nmcli --terse --fields NAME connection show | grep --line-regexp --fixed-strings "$1"
}

function is_activated {
    nmcli --terse --fields NAME,STATE connection show --active \
        | grep --line-regexp --fixed-strings "$1:activated"
}

function is_ignored {
    device_state "$1" && ! is_listed "$1" && [[ $(device_state "$1") == unmanaged ]]
}

# add_tunnel <name> <address>
function add_tunnel {
    ip link add "$1" type wireguard
    ip address add "$2/32" dev "$1"
    ip link set "$1" up
}

# ACTIVE-PATH is another one after each activation.
function connection_of_user {
    nmcli --terse --fields NAME,UUID,DBUS-PATH,ACTIVE-PATH,STATE connection show --active \
        | grep '^of-user:'
    ip address show of-user
    ip route show table all dev of-user
    systemctl show --property MainPID --property NRestarts NetworkManager
}

function has_address {
    ip -brief address show "$1" | grep --fixed-strings "$2"
}

function dns_is_from_krtek {
    grep '^nameserver 127\.0\.10\.53$' /etc/resolv.conf && has_address krtek-names 192.0.0.54
}

function dns_is_from_user {
    grep '^nameserver 10\.66\.0\.53$' /etc/resolv.conf
}

function start_network_manager {
    # It learns from udev when an interface is complete.
    systemctl unmask systemd-udevd NetworkManager
    cat > /etc/NetworkManager/conf.d/00-test.conf <<END
[main]
no-auto-default=*
rc-manager=file
dns=default
[device-test]
match-device=interface-name:eth0;interface-name:cable
managed=0
END
    # Or somebody's question over D-Bus starts it, and it manages DNS then.
    systemctl mask --now systemd-resolved
    # The container has a file of its own there.
    cp /etc/resolv.conf "$state/resolv.conf"
    umount /etc/resolv.conf 2> /dev/null || true
    rm -f /etc/resolv.conf
    systemctl start systemd-udevd NetworkManager
    within 20 nmcli general
    nmcli connection add type dummy ifname of-user con-name of-user ipv6.method disabled \
        ipv4.method manual ipv4.addresses 10.66.0.1/24 ipv4.dns 10.66.0.53
}

function stop_network_manager {
    nmcli connection delete of-user
    systemctl stop NetworkManager
    # It may not have come to that.
    ip link delete of-user 2> /dev/null || true
    systemctl mask NetworkManager systemd-udevd
    systemctl unmask systemd-resolved
    rm -f /etc/NetworkManager/conf.d/00-test.conf "$user_settings"
    cp --remove-destination "$state/resolv.conf" /etc/resolv.conf
}

# NetworkManager needs a moment for a new interface, and nothing is listed until then. So this waits for
# one that was made later and that it does list.
function has_seen_new_interfaces {
    ip link delete later 2> /dev/null || true
    add_tunnel later 10.66.9.1
    within 10 is_listed later
}

function beside_network_manager {
    expect "NetworkManager runs" start_network_manager
    expect "with a connection of the user" within 10 is_activated of-user
    start_home
    # The service doesn't know this one, so it stays as it is.
    add_tunnel krtek-wg7 10.66.7.1
    expect "it takes a tunnel for a connection of the user" within 10 is_listed krtek-wg7
    connection_of_user > "$state/user-before"

    expect "Krtek can be installed" install_krtek
    expect "a tunnel that was there is ignored" is_ignored krtek-wg7
    expect "and keeps its address" has_address krtek-wg7 10.66.7.1
    connection_of_user > "$state/user-after"
    expect_same "the user's connection is as before" user-before user-after
    ip link delete krtek-wg7

    [[ $distribution != arch ]] || systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "the daemon runs" within 30 is_running
    connect_home
    expect "WireGuard connects" within 20 is_connected
    add_tunnel krtek-mullvad 10.66.8.1
    expect "NetworkManager lists tunnels of others" has_seen_new_interfaces
    expect "but not krtek-wg" is_ignored krtek-wg
    expect "and not krtek-mullvad" is_ignored krtek-mullvad
    expect_not "it can't disconnect krtek-wg" nmcli device disconnect krtek-wg
    expect_not "nor krtek-mullvad" nmcli device disconnect krtek-mullvad
    expect "home answers" within 10 reaches_home
    ip link delete krtek-mullvad

    expect "NetworkManager manages DNS" dns_is_from_user
    krtek split-dns domains set home.test > /dev/null
    krtek split-dns server 192.168.50.53 > /dev/null
    krtek split-dns through wireguard > /dev/null
    krtek split-dns on > /dev/null
    expect "the service can set DNS through it" within 20 dns_is_from_krtek
    sleep 3
    expect "and it stays set" dns_is_from_krtek
    krtek split-dns off > /dev/null
    expect "after that, DNS is as before" within 10 dns_is_from_user

    # Which replaces Krtek's.
    printf '[keyfile]\nunmanaged-devices=interface-name:something\n' > "$user_settings"
    nmcli general reload conf
    krtek wireguard off > /dev/null
    krtek wireguard on > /dev/null
    expect "WireGuard connects with a list of the user's own" within 20 is_connected
    expect "NetworkManager has seen that" has_seen_new_interfaces
    expect "krtek-wg is still ignored" is_ignored krtek-wg
    rm "$user_settings"

    connection_of_user > "$state/user-before"
    expect "Krtek can be updated" install_krtek
    expect "the daemon runs after an update" within 30 is_running
    expect "it connects again" within 20 is_connected
    expect "NetworkManager has seen the new tunnel" has_seen_new_interfaces
    expect "it is ignored" is_ignored krtek-wg
    connection_of_user > "$state/user-after"
    expect_same "the user's connection is still as before" user-before user-after

    systemctl kill --signal=SIGSTOP NetworkManager
    expect "Krtek can be updated while NetworkManager hangs" install_krtek
    systemctl kill --signal=SIGCONT NetworkManager
    expect "the daemon runs after that" within 30 is_running

    ip link delete later
    expect "Krtek can be removed" remove_krtek
    expect "nothing is left" leaves_nothing
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
    expect "NetworkManager is off again" stop_network_manager
}

function networkd_state {
    networkctl --json=short status "$1" | grep --only-matching '"AdministrativeState":"[a-z]*"'
}

function networkd_ignores {
    networkd_state "$1" | grep unmanaged
}

function networkd_manages {
    networkd_state "$1" | grep --extended-regexp 'configured|configuring'
}

function interface_of_user {
    ip address show of-user
    ip route show table all dev of-user
    systemctl show --property MainPID --property NRestarts systemd-networkd
}

# systemd-networkd, with a file of the user that is for every interface.
function start_networkd {
    local folder=/etc/systemd/network
    mkdir -p "$folder"
    printf '[Match]\nName=eth0 cable\n[Link]\nUnmanaged=yes\n' > "$folder/00-test.network"
    printf '[Match]\nName=of-user\n[Network]\nAddress=10.66.0.1/24\n' > "$folder/20-test.network"
    printf '[Match]\nName=*\n[Network]\nDHCP=yes\n' > "$folder/90-test.network"
    systemctl unmask systemd-udevd
    # It runs in some of the containers.
    systemctl is-active systemd-networkd > "$state/networkd" || true
    systemctl restart systemd-udevd systemd-networkd
    # It waits for what udev says about an interface, and that is only told of new ones here.
    ip link add of-user type dummy
    within 20 has_address of-user 10.66.0.1
}

function stop_networkd {
    ip link delete of-user
    systemctl mask systemd-udevd
    rm /etc/systemd/network/*-test.network
    if grep --quiet --line-regexp active "$state/networkd"; then
        systemctl restart systemd-networkd
    else
        systemctl stop systemd-networkd.socket systemd-networkd
    fi
}

function beside_networkd {
    start_home
    expect "systemd-networkd runs" start_networkd
    add_tunnel krtek-wg7 10.66.7.1
    expect "it takes a tunnel for one of the user's networks" within 10 networkd_manages krtek-wg7
    ip link delete krtek-wg7
    interface_of_user > "$state/user-before"
    expect "Krtek can be installed" install_krtek
    [[ $distribution != arch ]] || systemctl enable --now krtek-daemon > /dev/null 2>&1
    expect "the daemon runs" within 30 is_running
    connect_home
    expect "WireGuard connects" within 20 is_connected
    add_tunnel later 10.66.9.1
    expect "systemd-networkd manages a tunnel that came later" within 10 networkd_manages later
    expect "but not krtek-wg" networkd_ignores krtek-wg
    expect "home answers" within 10 reaches_home
    expect "Krtek can be updated" install_krtek
    expect "it connects again" within 30 is_connected
    expect "home answers again" within 10 reaches_home
    interface_of_user > "$state/user-after"
    expect_same "the user's interface is as before" user-before user-after
    ip link delete later
    expect "Krtek can be removed" remove_krtek
    expect "nothing is left" leaves_nothing
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
    expect "systemd-networkd is off again" stop_networkd
}
