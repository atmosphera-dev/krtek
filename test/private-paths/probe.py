#!/usr/bin/env python3
"""Client-side traffic. Prints one JSON object; the servers' logs are the proof.

probe.py udp ADDRESS TOKEN [SIZE]   one datagram, wait for the echo
probe.py tcp ADDRESS TOKEN [SIZE]   one connection, send SIZE bytes, read the echo
probe.py stream ADDRESS TOKEN SECONDS   a datagram every millisecond and data on one open connection
probe.py flood TOKEN SECONDS ADDRESS...   a datagram and a SYN per address every 10 ms
"""

import errno
import json
import socket
import sys
import time

DF_V4, DF_V6 = 10, 23  # IP_MTU_DISCOVER, IPV6_MTU_DISCOVER
PMTUDISC_DO = 2


def family(address):
    return socket.AF_INET6 if ":" in address else socket.AF_INET


def failure(error):
    return {"ok": False, "error": errno.errorcode.get(error.errno, str(error)) if error.errno else str(error)}


def udp(address, token, size=0, timeout=1.5):
    with socket.socket(family(address), socket.SOCK_DGRAM) as sock:
        sock.settimeout(timeout)
        level, option = (41, DF_V6) if ":" in address else (0, DF_V4)
        sock.setsockopt(level, option, PMTUDISC_DO)
        try:
            sock.connect((address, 7))
            sock.send(token.encode().ljust(size, b"."))
            return {"ok": True, **json.loads(sock.recv(65535))}
        except OSError as error:
            return failure(error)


def tcp(address, token, size=0, timeout=4):
    with socket.socket(family(address), socket.SOCK_STREAM) as sock:
        sock.settimeout(timeout)
        try:
            sock.connect((address, 7))
            sock.sendall(token.encode().ljust(size, b"."))
            sock.shutdown(socket.SHUT_WR)
            return {"ok": True, **json.loads(sock.recv(65535))}
        except OSError as error:
            return failure(error)


def flood(token, seconds, addresses):
    """Keep sending through a transition, then report when echoes were missing."""
    socks = {}
    for address in addresses:
        sock = socks[address] = socket.socket(family(address), socket.SOCK_DGRAM)
        sock.setblocking(False)
    sent, echoes, errors = 0, [], {}
    start = time.time()
    while time.time() - start < seconds:
        for address, sock in socks.items():
            try:
                sock.sendto(f"{token}-{sent}".encode(), (address, 7))
            except OSError as error:
                name = errno.errorcode.get(error.errno, "?")
                errors[name] = errors.get(name, 0) + 1
            try:
                while sock.recv(2048):
                    echoes.append(time.time())
            except OSError:
                pass
            # A fresh connection each time, because an open one keeps its cached route.
            with socket.socket(family(address), socket.SOCK_STREAM) as syn:
                syn.setblocking(False)
                syn.connect_ex((address, 7))
        sent += 1
        time.sleep(0.01)
    edges = [start, *echoes, time.time()]
    gap = max(later - earlier for earlier, later in zip(edges, edges[1:]))
    return {
        "sent": sent,
        "echoes": len(echoes),
        "longest_gap": round(gap, 2),
        "last_echo_before_end": round(edges[-1] - edges[-2], 2),
        "errors": errors,
    }


def stream(address, token, seconds):
    """Fine-grained traffic for measuring short windows, including an established connection."""
    datagrams = socket.socket(family(address), socket.SOCK_DGRAM)
    datagrams.setblocking(False)
    connection = socket.create_connection((address, 7), timeout=4)
    connection.setblocking(False)
    connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    start, sent = time.time(), 0
    while time.time() - start < seconds:
        for sock, target in ((datagrams, (address, 7)), (connection, None)):
            try:
                sock.sendto(token.encode(), target) if target else sock.send(token.encode())
            except OSError:
                pass
        sent += 1
        time.sleep(0.001)
    return {"sent": sent, "seconds": seconds}


def main():
    kind, *args = sys.argv[1:]
    if kind == "stream":
        result = stream(args[0], args[1], float(args[2]))
    elif kind == "flood":
        result = flood(args[0], float(args[1]), args[2:])
    else:
        result = {"udp": udp, "tcp": tcp}[kind](args[0], args[1], int(args[2]) if len(args) > 2 else 0)
    print(json.dumps(result))


if __name__ == "__main__":
    main()
