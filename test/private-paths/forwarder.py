#!/usr/bin/env python3
"""A throwaway DNS forwarder on loopback, only good enough to test the approach.

forwarder.py PLAN_FILE

The plan is read again for every question, so a changed plan applies at once:
  {"listen": ["127.0.10.53", "fd6b:7274:656b::53"], "listed": ["corp.home"],
   "home": {"server": "192.168.50.53", "mark": 27508},
   "other": {"server": "192.168.1.1", "mark": 27509} or null}

The marks tell the firewall that a query comes from here. Setting one needs
privileges, so an app cannot pretend.

A listed name goes to `home` or fails. It never tries `other`.
"""

import json
import socket
import socketserver
import struct
import sys
import threading

SO_MARK = 36
SERVFAIL = 2


def family(address):
    return socket.AF_INET6 if ":" in address else socket.AF_INET


def plan():
    with open(sys.argv[1], encoding="ascii") as file:
        return json.load(file)


def question_name(message):
    labels, at = [], 12
    while message[at]:
        labels.append(message[at + 1 : at + 1 + message[at]].decode("ascii", "replace").lower())
        at += 1 + message[at]
    return ".".join(labels)


def is_listed(name, listed):
    return any(name == domain or name.endswith("." + domain) for domain in listed)


def upstream_for(message, current):
    return current["home"] if is_listed(question_name(message), current["listed"]) else current["other"]


def failure(message):
    return message[:2] + struct.pack("!H", 0x8180 | SERVFAIL) + message[4:6] + bytes(6) + message[12:]


def read_exactly(stream, size):
    data = stream.read(size)
    if len(data) != size:
        raise OSError("short read")
    return data


def ask(message, upstream, tcp):
    kind = socket.SOCK_STREAM if tcp else socket.SOCK_DGRAM
    with socket.socket(family(upstream["server"]), kind) as sock:
        sock.settimeout(2)
        if upstream["mark"]:
            sock.setsockopt(socket.SOL_SOCKET, SO_MARK, upstream["mark"])
        sock.connect((upstream["server"], 53))
        if not tcp:
            sock.send(message)
            return sock.recv(65535)
        sock.sendall(struct.pack("!H", len(message)) + message)
        with sock.makefile("rb") as stream:
            return read_exactly(stream, struct.unpack("!H", read_exactly(stream, 2))[0])


def resolve(message, tcp):
    upstream = upstream_for(message, plan())
    try:
        return ask(message, upstream, tcp) if upstream else failure(message)
    except OSError:
        return failure(message)


class Udp(socketserver.BaseRequestHandler):
    def handle(self):
        message, sock = self.request
        sock.sendto(resolve(message, tcp=False), self.client_address)


class Tcp(socketserver.StreamRequestHandler):
    def handle(self):
        # Each message on the connection is routed by its own name.
        while len(size := self.rfile.read(2)) == 2:
            reply = resolve(read_exactly(self.rfile, struct.unpack("!H", size)[0]), tcp=True)
            self.wfile.write(struct.pack("!H", len(reply)) + reply)


def server(base, address, handler):
    kind = type("Server", (base,), {"daemon_threads": True, "allow_reuse_address": True, "address_family": family(address)})
    return kind((address, 53), handler)


def main():
    servers = [server(base, address, handler) for address in plan()["listen"]
               for base, handler in ((socketserver.ThreadingUDPServer, Udp), (socketserver.ThreadingTCPServer, Tcp))]
    for each in servers:
        threading.Thread(target=each.serve_forever, daemon=True).start()
    threading.Event().wait()


if __name__ == "__main__":
    main()
