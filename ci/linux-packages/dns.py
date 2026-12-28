"""DNS servers and questions for split-dns.sh. Python has no DNS library of its own.

dns.py serve <tag> <address> <port> <number> [<certificate> <key>]
    Answers every name with 203.0.113.<number>, except those with "nobody". Over UDP and TCP, or with a
    certificate over TLS. Prints the tag and each name.
dns.py ask <address> <port> <name>
    Prints the answer to one question.
dns.py load <file with the phase>
    Asks systemd-resolved all the time, for listed names (*.home.test) and others (*.example.org), each
    only once. The names begin with the phase and the time in milliseconds.
"""

import collections
import socket
import ssl
import struct
import sys
import threading
import time

RESOLVED = ("127.0.0.53", 53)


def question(number, name):
    labels = b"".join(bytes([len(label)]) + label.encode() for label in name.split("."))
    return struct.pack(">HHHHHH", number, 0x100, 1, 0, 0, 0) + labels + b"\0\0\1\0\1"


def answer(tag, number, message):
    position, labels = 12, []
    while message[position]:
        end = position + 1 + message[position]
        labels.append(message[position + 1 : end].decode())
        position = end
    name = ".".join(labels)
    kind = struct.unpack(">H", message[position + 1 : position + 3])[0]
    print(tag, name, flush=True)
    exists = "nobody" not in name
    record = b""
    if exists and kind == 1:
        address = socket.inet_aton(f"203.0.113.{number}")
        record = b"\xc0\x0c\0\x01\0\x01\0\0\0\x01\0\x04" + address
    counts = struct.pack(">HHHH", 1, 1 if record else 0, 0, 0)
    flags = b"\x81\x80" if exists else b"\x81\x83"
    return message[:2] + flags + counts + message[12 : position + 5] + record


def receive(connection, length):
    received = b""
    while len(received) < length:
        more = connection.recv(length - len(received))
        if not more:
            raise EOFError
        received += more
    return received


def serve_connection(connection, tag, number, tls):
    try:
        if tls:
            connection = tls.wrap_socket(connection, server_side=True)
        while True:
            length = struct.unpack(">H", receive(connection, 2))[0]
            reply = answer(tag, number, receive(connection, length))
            connection.sendall(struct.pack(">H", len(reply)) + reply)
    except (EOFError, OSError):
        connection.close()


def serve(tag, address, port, number, *certificate):
    tls = None
    if certificate:
        tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        tls.load_cert_chain(*certificate)
    family = socket.AF_INET6 if ":" in address else socket.AF_INET
    # With the number of the link that it is valid on, if any.
    place = socket.getaddrinfo(address, int(port), family, socket.SOCK_DGRAM)[0][4]
    server = socket.create_server(place, family=family)

    def accept():
        while True:
            arguments = (server.accept()[0], tag, number, tls)
            threading.Thread(target=serve_connection, args=arguments, daemon=True).start()

    if tls:
        return accept()
    threading.Thread(target=accept, daemon=True).start()
    datagrams = socket.socket(family, socket.SOCK_DGRAM)
    datagrams.bind(place)
    while True:
        message, client = datagrams.recvfrom(2000)
        datagrams.sendto(answer(tag, number, message), client)


def ask(address, port, name):
    asking = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    asking.settimeout(3)
    asking.connect((address, int(port)))
    asking.send(question(1, name))
    reply = asking.recv(2000)
    code, records = reply[3] & 0xF, struct.unpack(">H", reply[6:8])[0]
    if code or not records:
        sys.exit(f"No answer for {name}: code {code}, {records} records")
    print(socket.inet_ntoa(reply[-4:]))


def load(file):
    asking = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    asking.bind(("127.0.0.1", 0))
    number = 0
    while True:
        with open(file, encoding="utf-8") as phase:
            phase = phase.read().strip()
        number = (number + 1) & 0xFFFF
        # Every fifth is not listed.
        domain = "example.org" if number % 5 == 0 else "home.test"
        name = f"{phase}-{time.time_ns() // 1_000_000}-{number}.{domain}"
        try:
            asking.sendto(question(number, name), RESOLVED)
        except OSError:
            # systemd-resolved is starting.
            pass
        time.sleep(0.004)


def gaps(asked, tag, changes):
    """How long after each change of a claim names of that moment got to the server with this tag."""
    names = collections.defaultdict(list)
    with open(asked, encoding="utf-8") as lines:
        for line in lines:
            who, name = line.split()[:2]
            parts = name.split(".")[0].split("-")
            if who == tag and name.endswith("home.test") and parts[0].startswith("change"):
                names[parts[0]].append(int(parts[1]))
    with open(changes, encoding="utf-8") as lines:
        changed = dict(line.split() for line in lines)
    found = [max(names[change]) - int(at) for change, at in changed.items() if names[change]]
    count = sum(len(set(each)) for each in names.values())
    print(
        f"{len(changed)} changes, {len(found)} with a leak, {count} names,"
        f" longest gap {max(found, default=0)} ms"
    )


if __name__ == "__main__":
    {"serve": serve, "ask": ask, "load": load, "gaps": gaps}[sys.argv[1]](*sys.argv[2:])
