#!/usr/bin/env bash
# Run one reference case of the home tunnel against a real amneziawg-go server.
#
# usage: amneziawg_peer.sh CASE AMNEZIAWG_GO OUT -- COMMAND...
#
# Run only inside the assigned test guest, with passwordless sudo and a disk-backed TMPDIR.
# AMNEZIAWG_GO is a build of github.com/amnezia-vpn/amneziawg-go, tag v3.1.20261221.
# CASE is one of 1-6, 7a, 7b, 8, 10-14, 15a, 15b, 16a, 16b, 17, 18a and 18b; amneziawg_peer.py
# describes them.
# The server runs in its own network namespace with throwaway keys. COMMAND finds it through
# the KRTEK_AWG_* variables and must run exactly one test. OUT receives the capture and logs.
# In cases 11-14 and 17 the client's settings are a file, KRTEK_AWG_CONFIG: a configuration, or in case
# 14 an Amnezia link. COMMAND must run two tests: import_amneziawg_reference_config, which reads
# that file and writes what it saved to KRTEK_AWG_IMPORTED, and then the usual one, which connects
# with it.
set -euo pipefail

: "${TMPDIR:?Set TMPDIR inside the assigned guest workspace}"
if [[ $# -lt 5 || $4 != -- ]]; then
    echo "usage: $0 CASE AMNEZIAWG_GO OUT -- COMMAND..." >&2
    exit 2
fi
case_id=$1
server=$(realpath "$2")
mkdir -p "$3"
out=$(realpath "$3")
shift 4
peer=$(realpath "$(dirname "$0")")/amneziawg_peer.py
scratch=$(mktemp -d "$TMPDIR/amneziawg-peer.XXXXXXXX")
namespace=awgpeer
created=
services=()
export PYTHONDONTWRITEBYTECODE=1

in_namespace() {
    sudo -n ip netns exec "$namespace" "$@"
}

stop_capture() {
    if [[ -s $scratch/tcpdump.pid ]]; then
        sudo -n kill -INT "$(<"$scratch/tcpdump.pid")" 2>/dev/null || true
        wait "$capture" || true
        rm "$scratch/tcpdump.pid"
    fi
}

# Silence from a server that has exited would look like a refusal.
require_server() {
    local pid running
    running=$(jobs -rp)
    for pid in "${services[@]}"; do
        if ! grep -qx "$pid" <<<"$running"; then
            echo "case $case_id: the server or its echo service exited during the test" >&2
            exit 1
        fi
    done
}

stop_server() {
    sudo -n ip netns pids "$namespace" | xargs -r sudo -n kill 2>/dev/null || true
    wait "${services[@]}" || true
    services=()
}

cleanup() {
    stop_capture
    if [[ -n $created ]]; then
        stop_server
        sudo -n ip netns delete "$namespace"
        sudo -n rm -f /var/run/amneziawg/awg0.sock
    fi
    rm -r -- "$scratch"
}
trap cleanup EXIT

wait_until() {
    local what=$1
    shift
    for _ in {1..100}; do
        if "$@"; then return; fi
        sleep 0.1
    done
    echo "timed out waiting for $what" >&2
    exit 1
}

listening() {
    [[ -n $(in_namespace ss -Hlun "sport = :51820") ]]
}

# The capture keeps the order of the wire, so it is complete once it holds this last datagram.
end_capture() {
    printf 'capture end' >/dev/udp/10.77.20.2/9
    wait_until "the end of the capture" grep -aq 'capture end' "$out/wire.pcap"
    stop_capture
}

(
    umask 077
    for name in server client header other psk; do wg genkey >"$scratch/$name.key"; done
    for name in server client; do wg pubkey <"$scratch/$name.key" >"$scratch/$name.pub"; done
)
client_header=$scratch/header.key
if [[ $case_id == 7a ]]; then client_header=$scratch/other.key; fi
expected_tests=1
case $case_id in
    11 | 12 | 13 | 14 | 17) expected_tests=2 ;;
esac
case $case_id in
    3) mtu=1380 ;;
    10) mtu=1288 ;;
    17) mtu=1308 ;;
    *) mtu=1280 ;;
esac

sudo -n ip netns add "$namespace"
created=1
sudo -n ip link add awgc type veth peer name awgs netns "$namespace"
sudo -n ip address add 10.77.20.1/30 dev awgc
sudo -n ip link set awgc mtu 1500 up
sudo -n ip -n "$namespace" address add 10.77.20.2/30 dev awgs
# One segment per packet: the capture must show the datagrams as a real link carries them.
sudo -n ip -n "$namespace" link set awgs mtu 1500 gso_max_segs 1 up
sudo -n ip -n "$namespace" link set lo up

run=()
# One CPU gives the server a single handshake worker, so a flood can put it under load.
if [[ $case_id == 6 ]]; then run=(taskset -c 0); fi
in_namespace env LOG_LEVEL=verbose "${run[@]}" "$server" -f awg0 >"$out/server.log" 2>&1 &
services+=($!)
wait_until "the server's UAPI socket" sudo -n test -S /var/run/amneziawg/awg0.sock
sudo -n python3 "$peer" configure "$case_id" --private-key "$scratch/server.key" \
    --client-public-key "$scratch/client.pub" --header-key "$scratch/header.key" \
    --preshared-key "$scratch/psk.key"
sudo -n ip -n "$namespace" address add 203.0.113.20/32 dev awg0
sudo -n ip -n "$namespace" address add 2001:db8:240::20/128 dev awg0 nodad
sudo -n ip -n "$namespace" link set awg0 mtu "$mtu" up
sudo -n ip -n "$namespace" route add 10.12.34.56/32 dev awg0
sudo -n ip -n "$namespace" route add fd00:1234::56/128 dev awg0
wait_until "the server's UDP port" listening

in_namespace python3 "$peer" echo "$scratch/echo.ready" >"$out/echo.log" 2>&1 &
services+=($!)
wait_until "the echo service" test -e "$scratch/echo.ready"

# The inner shell expands its own variables, and the caller owns the capture.
# shellcheck disable=SC2016,SC2024
sudo -n sh -c 'echo $$ >"$1"; shift; exec "$@"' sh "$scratch/tcpdump.pid" \
    tcpdump -i awgc -s0 -U -B 16384 -w - \
    '(udp and host 10.77.20.2) or ip[6:2] & 0x3fff != 0' \
    >"$out/wire.pcap" 2>"$out/tcpdump.log" &
capture=$!
wait_until "the capture" grep -q "listening on" "$out/tcpdump.log"

export KRTEK_AWG_CASE=$case_id
export KRTEK_AWG_ENDPOINT=10.77.20.2:51820
KRTEK_AWG_CLIENT_KEY=$(<"$scratch/client.key")
KRTEK_AWG_SERVER_PUBLIC_KEY=$(<"$scratch/server.pub")
KRTEK_AWG_HEADER_KEY=$(<"$client_header")
export KRTEK_AWG_CLIENT_KEY KRTEK_AWG_SERVER_PUBLIC_KEY KRTEK_AWG_HEADER_KEY
if [[ $expected_tests == 2 ]]; then
    export KRTEK_AWG_CONFIG=$scratch/client.conf KRTEK_AWG_IMPORTED=$scratch/imported.txt
    python3 "$peer" client-config "$case_id" --client-key "$scratch/client.key" \
        --server-public-key "$scratch/server.pub" --header-key "$scratch/header.key" \
        --preshared-key "$scratch/psk.key" --endpoint "$KRTEK_AWG_ENDPOINT" >"$KRTEK_AWG_CONFIG"
fi
"$@" 2>&1 | tee "$out/test.log"

# A filter that matches no test also exits with 0.
if [[ $(grep -c '^test result: ok\. 1 passed; 0 failed' "$out/test.log") != "$expected_tests" ]]; then
    echo "case $case_id: the command did not run exactly $expected_tests test(s)" >&2
    exit 1
fi
require_server
# Left alone, the server would start another handshake and send past the end.
stop_server
end_capture
if ! grep -q '^0 packets dropped by kernel' "$out/tcpdump.log"; then
    echo "case $case_id: the capture is incomplete" >&2
    exit 1
fi
result=$(python3 "$peer" check "$case_id" --header-key "$client_header" "$out/wire.pcap")
echo "case $case_id: PASS $result" | tee "$out/verdict.txt"
