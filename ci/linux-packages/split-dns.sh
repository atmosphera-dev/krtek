# shellcheck shell=bash
# Split DNS beside systemd-resolved: whom it asks, compared with systemd-resolved alone, and that no
# listed name gets to anybody else, whatever changes meanwhile. A part of check.sh.
#
# Every DNS server here writes the names that it was asked for into $state/asked.

network=198.51.100.53
# As many routers advertise themselves.
router=fe80::53
# The user's own server, one of FallbackDNS=, and one of a company's VPN.
own=198.51.100.60
fallback=198.51.100.61
company=198.51.100.70
settings=/etc/systemd/resolved.conf.d/zz-test.conf

function dns_server {
    ip netns exec home python3 /test/dns.py serve "$@" >> "$state/asked" 2> /dev/null &
}

function trust_certificate {
    cd /home-server
    openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout tls.key -out tls.crt -subj /CN=dns.test \
        -addext "subjectAltName=DNS:dns.test,IP:$own,IP:$company" 2> /dev/null
    if [[ $distribution == debian ]]; then
        cp tls.crt /usr/local/share/ca-certificates/krtek-test.crt
        update-ca-certificates > /dev/null 2>&1
    else
        trust anchor --store tls.crt
    fi
    cd /
}

# Replaces resolved.conf, and gives the network a server again.
#
# configure <lines of resolved.conf> [server of the network]
function configure {
    printf '[Resolve]\nCache=no\nDNSSEC=no\nDNS=\nFallbackDNS=\n%b' "$1" > "$settings"
    restart_resolved
    resolvectl dns cable "${2-$network}"
    resolvectl domain cable ''
    resolvectl default-route cable yes
}

function restart_resolved {
    # It may start often here.
    systemctl reset-failed systemd-resolved
    systemctl restart systemd-resolved
    within 10 resolvectl status
}

function lookup {
    timeout 15 resolvectl query -4 --cache=no "$1"
}

function answers {
    lookup "$RANDOM$RANDOM.$1" | grep --fixed-strings "${2:-203.0.113.}"
}

function split_dns_is_on {
    krtek split-dns status | grep '^Split DNS: *On$'
}

function start_dns {
    local tls=(/home-server/tls.crt /home-server/tls.key) address
    start_home
    mkdir -p "$(dirname "$settings")"
    trust_certificate
    for address in $network $own $fallback $company; do
        ip -n home address add "$address/24" dev far
    done
    ip -n home address add 192.168.50.53/32 dev lo
    ip netns exec home sysctl --quiet --write net.ipv6.conf.all.disable_ipv6=0
    ip -n home address add "$router/64" dev far nodad
    ip route replace default via 198.51.100.22 dev cable metric 5
    : > "$state/asked"
    dns_server home 192.168.50.53 53 104
    dns_server network $network 53 101
    dns_server router "$router%far" 53 102
    dns_server own $own 53 160
    dns_server own-port $own 5353 161
    dns_server own-tls $own 853 162 "${tls[@]}"
    dns_server fallback $fallback 53 163
    dns_server company-port $company 5353 170
    dns_server company-tls $company 853 171 "${tls[@]}"
    python3 /test/dns.py serve here 127.0.0.77 53 164 >> "$state/asked" 2> /dev/null &
    # systemd-resolved may have port 5353 here, for names of neighbours.
    python3 /test/dns.py serve here-port 127.0.0.78 5300 165 >> "$state/asked" 2> /dev/null &
    # The container has a file of its own there.
    cp /etc/resolv.conf "$state/resolv.conf"
    umount /etc/resolv.conf 2> /dev/null || true
    systemctl enable --now systemd-resolved > /dev/null 2>&1
    ln --symbolic --force ../run/systemd/resolve/stub-resolv.conf /etc/resolv.conf
}

function stop_dns {
    pkill --full /test/dns.py || true
    rm -f "$settings"
    systemctl disable --now systemd-resolved > /dev/null 2>&1
    rm -rf /run/systemd/resolve/netif
    cp --remove-destination "$state/resolv.conf" /etc/resolv.conf
    ip route delete default via 198.51.100.22 dev cable metric 5
}

# Every server that was asked for a name. The first answer ends a lookup, and another server can take a
# little longer to write the name down. So this waits until nothing more is written.
function servers_asked_for {
    local before="" asked=none
    while [[ $asked != "$before" ]]; do
        before=$asked
        sleep 0.2
        asked=$(awk -v name="$1" '$2 == name { print $1 }' "$state/asked" | sort --unique | xargs)
    done
    echo "$asked"
}

# Whom systemd-resolved asks in one setup, for a name that exists, one that does not, and one of a
# company.
#
# setup <what> <lines of resolved.conf> [server of the network] [command]
function setup {
    local name asked
    configure "$2" "${3-$network}"
    ${4:-true}
    sleep "$settling"
    for name in www.example.org nobody.example.org mail.corp.test $listed; do
        : > "$state/asked"
        lookup "$name" > /dev/null 2>&1 || true
        asked=$(servers_asked_for "$name")
        echo "$1 | $name | $asked"
    done
}

# setups <listed name, if any>
function setups {
    local listed=$1 every="Domains=~.\n" tls="DNS=$own#dns.test\nDNSOverTLS=yes\n"
    local wants_every_name="resolvectl domain cable ~."
    local is_no_default="resolvectl default-route cable no"
    setup "no server of the user" ""
    setup "DNS=" "DNS=$own\n"
    setup "DNS= for every name" "DNS=$own\n$every"
    setup "DNS= for a company" "DNS=$own\nDomains=~corp.test\n"
    setup "DNS= for every name, the network has the company" "DNS=$own\n$every" $network \
        "resolvectl domain cable corp.test"
    setup "both want every name" "DNS=$own\n$every" $network "$wants_every_name"
    setup "DNS=, the network wants every name" "DNS=$own\n" $network "$wants_every_name"
    setup "DNS=, the network is no default route" "DNS=$own\n" $network "$is_no_default"
    setup "FallbackDNS=" "FallbackDNS=$fallback\n"
    setup "FallbackDNS=, a network without a server" "FallbackDNS=$fallback\n" ""
    setup "FallbackDNS=, the network is no default route" "FallbackDNS=$fallback\n" $network \
        "$is_no_default"
    setup "DNS= and FallbackDNS=" "DNS=$own\nFallbackDNS=$fallback\n" ""
    setup "a network with a link-local server" "" $router
    setup "DNS= on this machine" "DNS=127.0.0.77\n"
    setup "DNS= on this machine with a port, for every name" "DNS=127.0.0.78:5300\n$every"
    setup "DNS= with a port" "DNS=$own:5353\n"
    setup "DNS= with a port, for every name" "DNS=$own:5353\n$every"
    setup "DNS= over TLS" "$tls"
    setup "DNS= over TLS for every name" "$tls$every"
    setup "DNS= over TLS, the network wants every name" "$tls" $network "$wants_every_name"
}

# Or a setup would be the same with and without Krtek because nobody answers.
function every_server_was_asked {
    local server
    for server in network router own own-port own-tls fallback here here-port; do
        grep --extended-regexp "\| (.* )?$server( |\$)" "$1" || { echo "not asked: $server"; return 1; }
    done
}

function turn_split_dns_on {
    krtek split-dns on > /dev/null
    within 20 split_dns_is_on
}

# In one step, since it is read all the time.
function phase {
    echo "$1" > "$state/phase.new"
    mv "$state/phase.new" "$state/phase"
}

# A company's VPN with a claim to the listed names. It tells its server first, as many do.
#
# company_vpn <server> <DNS over TLS> <domain...>
function company_vpn {
    ip link add company type dummy
    ip address add 172.31.0.1/32 dev company
    ip link set company up
    resolvectl dns company "$1"
    resolvectl dnsovertls company "$2"
    shift 2
    resolvectl domain company "$@"
    resolvectl default-route company no
}

# systemd-resolved hears late that Krtek's names are to go, and somebody turns split DNS on again meanwhile.
# What was asked while it was on may be read only when the names are gone, and has to stay at home, too.
function off_and_on_while_resolved_is_slow {
    local pid
    for _ in 1 2 3 4 5; do
        pid=$(systemctl show --property MainPID --value systemd-resolved)
        kill -STOP "$pid"
        sleep 0.1
        krtek split-dns off > /dev/null
        # Not before that: until then the status says that it is on.
        phase turned-off
        (sleep 0.7; kill -CONT "$pid") &
        krtek split-dns on > /dev/null
        within 20 split_dns_is_on
        phase on-again
        # Until the servers that are asked with encryption are open again, and a moment more.
        sleep 3.5
    done
}

# As at the start of the computer: nobody has left anything, and the block of the startup comes first.
# What is looked up meanwhile goes on when that ends.
function start_like_the_computer {
    phase stopped
    echo "service stops" >> "$state/asked"
    systemctl stop krtek-daemon
    systemctl restart krtek-early-boot-blocking
    # It has no connection from before the block, either.
    restart_resolved
    echo "service starts" >> "$state/asked"
    phase starts
    sleep 1
    systemctl start krtek-daemon
    within 30 split_dns_is_on
}

# Kills the daemon, and systemd does not start it again.
function kill_krtek_for_good {
    mkdir -p /etc/systemd/system/krtek-daemon.service.d
    printf '[Service]\nRestart=no\n' > /etc/systemd/system/krtek-daemon.service.d/zz-test.conf
    systemctl daemon-reload
    # Krtek may take a look at the settings now, and nothing is open as long as that takes.
    sleep 2
    systemctl kill --signal=SIGKILL krtek-daemon
    within 10 sh -c '! systemctl is-active krtek-daemon'
}

# Everything that can change, while listed names are looked up all the time.
#
# changes <kind of the user's own server> <lines of resolved.conf>
function changes {
    local kind=$1 lines=$2 load
    configure "$lines"
    phase before
    : > "$state/asked"
    python3 /test/dns.py load "$state/phase" &
    load=$!
    sleep 1
    phase turned-on
    expect "split DNS can be turned on" turn_split_dns_on
    phase on
    sleep 2

    phase forgotten
    systemctl stop systemd-resolved
    rm -rf /run/systemd/resolve/netif
    configure "$lines"
    sleep 2
    phase resolved-restarts
    restart_resolved
    sleep 2
    off_and_on_while_resolved_is_slow
    phase company-port
    company_vpn "$company:5353" no '~home.test'
    sleep 2
    ip link delete company
    phase company-tls
    company_vpn "$company#dns.test" yes '~lab.home.test' '~home.test'
    sleep 2
    ip link delete company
    phase vpn
    wg-quick-for-tests up vpn > /dev/null 2>&1
    sleep 2
    wg-quick-for-tests down vpn > /dev/null 2>&1
    sleep 1
    phase same-claim-in-the-settings
    configure "${lines}Domains=~home.test\n"
    sleep 2
    configure "$lines"
    sleep 2
    # Without an account it can't connect, and blocks everything as long as it is on.
    phase mullvad-on
    krtek connect > /dev/null 2>&1 || true
    sleep 2
    phase mullvad-off
    krtek disconnect --wait > /dev/null
    sleep 1
    phase daemon-restarts
    systemctl restart krtek-daemon
    within 20 is_connected
    sleep 1
    for _ in 1 2 3; do
        start_like_the_computer
        sleep 2
    done
    phase killed
    kill_krtek_for_good
    sleep 1
    expect "$kind: other names are found while the daemon is dead" within 5 answers example.org
    expect_not "$kind: listed ones are not" answers home.test
    restart_resolved
    rm -r /etc/systemd/system/krtek-daemon.service.d
    systemctl daemon-reload
    systemctl start krtek-daemon
    within 30 split_dns_is_on
    phase back
    expect "$kind: listed names are found again" within 30 answers home.test 203.0.113.104
    phase off
    krtek split-dns off > /dev/null
    # The last questions are still answered.
    within 20 says '^Split DNS: *Off$'
    sleep 1
    kill "$load"
    wait "$load" 2> /dev/null || true

    # What systemd-resolved began before split DNS was on, it repeats after five seconds. That may be after the
    # service was stopped again, and then nobody keeps it.
    awk '$1 == "service" { is_stopped = $2 == "stops"; next }
        is_stopped && $2 ~ /^starts-/ { next }
        $2 ~ /home\.test$/ && $1 != "home" && $2 !~ /^(before|turned-on|turned-off|stopped|off)-/' "$state/asked" \
        > "$state/leaked"
    [[ ! -s $state/leaked ]] || { head -20 "$state/leaked" >&2; fail "$kind: no listed name gets out"; }
    # Which also shows that the counting works.
    grep --quiet --invert-match '^home ' <(grep '^[a-z-]* before-.*home.test$' "$state/asked") \
        || fail "$kind: listed names get out without split DNS"
    pass "$kind: no listed name gets out, whatever changes"
    expect_not "$kind: nothing is left when it is off" ip link show krtek-names
    expect_not "$kind: nor any claim" sh -c 'resolvectl domain | grep home.test'
    expect_not "$kind: nor a table" sh -c 'nft list tables | grep -E "krtek-private-(dns|redirect)"'
}

function says {
    krtek split-dns status | grep --extended-regexp "$1"
}

function resolves_one_label {
    printf '[Resolve]\nResolveUnicastSingleLabel=%s\n' "$2" > "$1/zz-$3.conf"
    systemctl reload-or-restart systemd-resolved
}

# A server that would get listed names is blocked for systemd-resolved, with a reason.
function blocked_servers {
    local tls="DNS=$own#dns.test\nDNSOverTLS=yes\nDomains=~.\n"
    configure "$tls"
    krtek split-dns domains set home.test nas > /dev/null
    expect "split DNS can be turned on" turn_split_dns_on
    expect "no server is blocked without a reason" within 10 answers example.org 203.0.113.162
    expect_not "and none is named" says '^Blocked server'

    company_vpn "$company:5353" no '~corp.test' '~lab.home.test'
    expect "a server with a claim to a listed name is named" \
        within 10 says "^Blocked server: *$company:5353 \(company\).*lab.home.test"
    # systemd-resolved asks only those with the closest claim, so Krtek has to have the same one.
    expect "listed names are found all the same" within 10 answers lab.home.test 203.0.113.104
    expect_not "names that only it knows are not" answers corp.test
    expect "another program may ask it" \
        test "$(python3 /test/dns.py ask $company 5353 app.corp.test)" == 203.0.113.170
    ip link delete company
    restart_resolved

    mkdir -p /run/systemd/resolved.conf.d
    resolves_one_label /run/systemd/resolved.conf.d yes one
    expect "names with one label are a reason, with the setting and the entry" \
        within 10 says "^Blocked server: *$own:853 .*\"nas\".*ResolveUnicastSingleLabel=yes"
    : > "$state/asked"
    lookup nas > /dev/null 2>&1 || true
    expect "such a name goes home only" test "$(awk '$2 == "nas" { print $1 }' "$state/asked" | sort -u)" == home
    resolves_one_label /etc/systemd/resolved.conf.d no two
    # What was looked up before can go on.
    restart_resolved
    expect "a later file can turn that off" within 10 answers example.org 203.0.113.162
    expect_not "and nothing is blocked any more" says '^Blocked server'
    rm /run/systemd/resolved.conf.d/zz-one.conf /etc/systemd/resolved.conf.d/zz-two.conf
    krtek split-dns off > /dev/null
}

# At home, in a network without a DNS server of its own or with a public one. A virtual LAN counts as a
# network, other than the cable of a container.
#
# at_home_with <lines of resolved.conf> [server of the network]
function at_home_with {
    configure "$1" ""
    resolvectl default-route cable no
    resolvectl dns lan "${2:-}"
    resolvectl default-route lan yes
}

# Whom systemd-resolved asks for a listed name and for another one. Both have to be found.
function asked_at_home {
    local name
    for name in "$RANDOM.home.test" "$RANDOM.example.org"; do
        : > "$state/asked"
        lookup "$name" > /dev/null || echo "$name is not found"
        awk -v name="$name" '$2 == name { print $1 }' "$state/asked" | sort --unique | xargs
    done
}

# There listed names are nothing special, and looked up as without Krtek.
function names_that_are_nothing_special {
    local plain="DNS=$own\nDomains=~.\n" lines server
    local encrypted="DNS=$own#dns.test\nDNSOverTLS=yes\nDomains=~.\n"
    krtek split-dns domains set home.test > /dev/null
    ip link add link cable name lan type vlan id 5
    ip address add 10.77.0.2/24 dev lan
    ip link set lan up
    ip route replace default via 10.77.0.1 dev lan metric 1
    krtek wireguard conditions pause-on --group ethernet,range=10.77.0.0/16 > /dev/null
    for server in "" "$network"; do
        for lines in "$plain" "$encrypted"; do
            at_home_with "$lines" "$server"
            sleep "$settling"
            asked_at_home > "$state/asked-alone"
            turn_split_dns_on
            expect "listed names are nothing special here" within 10 says '^Asked now: *Like all other'
            sleep "$settling"
            asked_at_home > "$state/asked-at-home"
            expect_same "and go where all others go, also to a server of the whole system" \
                asked-alone asked-at-home
            krtek split-dns off > /dev/null
        done
    done
    # Away from home, they only go there.
    turn_split_dns_on
    ip address flush dev lan
    ip address add 10.88.9.2/24 dev lan
    ip route replace default via 10.88.9.1 dev lan metric 1
    expect "in another network, they go home again" within 10 says '^Asked now:.*WireGuard'
    within 20 split_dns_is_on
    expect "and only there" test "$(asked_at_home | head -1)" == home
    krtek split-dns off > /dev/null
    krtek wireguard conditions off > /dev/null
    ip link delete lan
}

# systemd-resolved uses a new claim of a server that it knows before anybody hears of it. How long that
# lasts is only written down.
#
# known_server_gets_a_claim <its tag> <server> <DNS over TLS> <address in its answers>
function known_server_gets_a_claim {
    local tag=$1 server=$2 tls=$3 address=$4 load change
    configure "DNS=$own:5353\n"
    krtek split-dns domains set home.test > /dev/null
    expect "split DNS can be turned on" turn_split_dns_on
    phase waiting
    : > "$state/asked"
    : > "$state/changes"
    python3 /test/dns.py load "$state/phase" &
    load=$!
    for change in $(seq 10); do
        company_vpn "$server" "$tls" '~corp.test'
        within 10 answers corp.test "$address" || fail "$tag: a new server is asked for its own names"
        # Until its settings have settled, the forwarder may have asked it.
        sleep 2
        phase "change$change"
        sleep 0.1
        echo "change$change $(date +%s%3N)" >> "$state/changes"
        resolvectl domain company '~corp.test' '~home.test'
        within 10 says '^Blocked server' || fail "$tag: a new claim is noticed"
        phase blocked
        sleep 1
        ip link delete company
        phase waiting
        restart_resolved
        sleep 1
    done
    kill "$load"
    wait "$load" 2> /dev/null || true
    expect_not "$tag: once it is named, the server gets no listed name" \
        grep --extended-regexp '^[a-z-]+ (blocked|waiting)-.*home\.test$' <(grep -v '^home ' "$state/asked")
    pass "$tag, known before: $(python3 /test/dns.py gaps "$state/asked" "$tag" "$state/changes")"
    krtek split-dns off > /dev/null
}

function split_dns {
    local settling=0.5
    start_dns
    prepare_vpn
    setups "" > "$state/setups-alone"
    expect "every DNS server of the setups works" every_server_was_asked "$state/setups-alone"
    turn_on
    connect_home
    krtek split-dns domains set home.test > /dev/null
    krtek split-dns server 192.168.50.53 > /dev/null
    krtek split-dns through wireguard > /dev/null
    expect "WireGuard connects" within 20 is_connected
    configure ""
    expect "split DNS can be turned on" turn_split_dns_on
    # Until systemd-resolved has been looked at after its restart.
    settling=2
    setups nas.home.test > "$state/setups"
    grep --invert-match ' | nas.home.test | ' "$state/setups" > "$state/setups-others"
    expect_same "the same servers are asked in $(grep -c nobody "$state/setups") setups" \
        setups-alone setups-others
    expect_not "and only the one at home for a listed name" \
        sh -c "grep ' | nas.home.test | ' '$state/setups' | grep -v ' | home\$'"
    krtek split-dns off > /dev/null

    changes "port 53" "DNS=$own\nDomains=~.\n"
    changes "own port" "DNS=$own:5353\nDomains=~.\n"
    changes "encrypted" "DNS=$own#dns.test\nDNSOverTLS=yes\nDomains=~.\n"
    blocked_servers
    names_that_are_nothing_special
    known_server_gets_a_claim company-port "$company:5353" no 203.0.113.170
    known_server_gets_a_claim company-tls "$company#dns.test" yes 203.0.113.171

    turn_split_dns_on
    expect "Krtek can be removed while it is on" remove_krtek
    expect "nothing is left" leaves_nothing
    expect_not "nor of split DNS" sh -c 'ip link show krtek-names || resolvectl domain | grep home.test'
    expect "names are found as before" within 10 answers example.org
    rm -rf /etc/krtek /var/log/krtek /var/cache/krtek
    stop_dns
}
