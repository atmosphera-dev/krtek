#!/usr/bin/env python3
"""Controls for the capture checks of the AmneziaWG reference cases; sends no packets."""
import base64
from dataclasses import replace
import json
import struct
import unittest
import zlib

import amneziawg_peer as peer
from amneziawg_peer import CASES, CheckError, Datagram, client_settings

KEY = bytes(range(32))
FLOOD = 7


def packet(name, settings, filler=0, mac2=False, key=KEY):
    """Wire bytes of one packet, with a zero nonce where there is header protection."""
    index = list(peer.SIZES).index(name)
    message = bytearray(peer.SIZES[name] + filler)
    message[:4] = settings.h[index][0].to_bytes(4, "little")
    if mac2:
        message[-1] = 1
    if settings.protected:
        covered = 16 if name == "data" else len(message)
        stream = b"".join(peer.chacha20_block(key, i, bytes(12)) for i in range(3))
        message[:covered] = bytes(a ^ b for a, b in zip(message[:covered], stream))
    return bytes(settings.s[index]) + bytes(message)


def client(payload, port=5, **options):
    return Datagram(True, port, payload, len(payload) + 28, **options)


def server(payload, port=5):
    return Datagram(False, port, payload, len(payload) + 28)


def prelude(settings):
    count, low, _ = settings.junk
    return ([client(b"xx" + peer.I1_FIXED)] * settings.i1 + [client(b"\xff" * low)] * count
            + [client(packet("initiation", settings))])


def tunnel(case, largest=0):
    settings = client_settings(case)
    data = packet("data", settings, 16)
    full = [replace(side(data), ip_size=largest) for side in (client, server)] if largest else []
    return prelude(settings) + [server(packet("response", settings))] + [client(data), server(data)] * 1000 + full


class AmneziaWgPeerTest(unittest.TestCase):
    def refuses(self, case, datagrams, reason):
        with self.assertRaisesRegex(CheckError, reason):
            peer.check(case, datagrams, KEY)

    def test_chacha20_matches_rfc_8439(self):
        block = peer.chacha20_block(KEY, 1, bytes.fromhex("000000090000004a00000000"))
        self.assertEqual(block[:16].hex(), "10f1e7e4d13b5915500fdd1fa32071c4")
        self.assertEqual(peer.chacha20_block(bytes(32), 0, bytes(12))[:8].hex(), "76b8e0ada0f13d90")

    def test_frame_ends_with_the_peer_and_a_blank_line(self):
        frame = peer.server_frame("4", b"\1" * 32, b"\2" * 32, b"\3" * 32, b"\4" * 32)
        self.assertTrue(frame.startswith("set=1\nprivate_key=0101"))
        self.assertIn("\ns4=12\nh1=1\n", frame)
        self.assertIn("\nheader_protection_key=0303", frame)
        self.assertLess(frame.index("random_trailers=1"), frame.index("public_key=0202"))
        self.assertTrue(frame.endswith("allowed_ip=fd00:1234::56/128\n\n"))
        frame = peer.server_frame("3", b"\1" * 32, b"\2" * 32, b"\3" * 32, b"\4" * 32)
        self.assertIn("\nh1=100000-199999\n", frame)
        self.assertNotIn("header_protection_key", frame)

    def test_only_imported_cases_use_a_preshared_key_and_a_client_file(self):
        keys = {name: name.upper() for name in
                ("client_key", "server_public_key", "header_key", "preshared_key")}
        for case in CASES:
            frame = peer.server_frame(case, b"\1" * 32, b"\2" * 32, b"\3" * 32, b"\4" * 32)
            self.assertEqual("\npreshared_key=0404" in frame, case in peer.IMPORTS)
        for case in peer.IMPORTS:
            text = peer.client_config(case, "10.77.20.2:51820", **keys)
            self.assertEqual(text.startswith("vpn://"), case == "14")
            if case == "14":
                payload = base64.urlsafe_b64decode(text[len("vpn://"):] + "==")
                link = zlib.decompress(payload[4:])
                self.assertEqual(int.from_bytes(payload[:4], "big"), len(link))
                container = json.loads(link)["containers"][0]
                text = json.loads(container["awg"]["last_config"])["config"]
            self.assertIn("\nEndpoint = 10.77.20.2:51820\n", text)
            self.assertIn("\nPrivateKey = CLIENT_KEY\n", text)
            self.assertIn("\nPresharedKey = PRESHARED_KEY\n", text)
            self.assertEqual("= HEADER_KEY\n" in text, CASES[case].protected)
            self.assertNotRegex(text, "[{}]")

    def test_echo_can_be_late_or_silent(self):
        filler = bytes(peer.FILLER)
        self.assertEqual(peer.echo_delay(filler + b"nonce"), 0)
        self.assertEqual(peer.echo_delay(filler + b"LATER7"), 7)
        self.assertIsNone(peer.echo_delay(filler + b"SILENT"))

    def test_classifies_every_packet_of_every_case(self):
        for case in CASES:
            settings = client_settings(case)
            for name in peer.SIZES:
                self.assertEqual(peer.classify(packet(name, settings), settings, KEY), name)
            self.assertEqual(peer.classify(b"\xff" * 60, settings, KEY), "other")
            self.assertEqual(peer.classify(b"", settings, KEY), "other")
        settings = CASES["4"]
        self.assertEqual(peer.classify(packet("initiation", settings) + b"tail", settings, KEY), "initiation")
        self.assertEqual(peer.classify(packet("initiation", settings), settings, bytes(32)), "other")

    def test_reads_datagrams_and_refuses_fragments(self):
        def capture(flags, payload=b"abc"):
            ip = struct.pack(">BBHHHBBH4s4s", 0x45, 0, 28 + len(payload), 0, flags, 64, 17, 0,
                             bytes((10, 77, 20, 1)), bytes((10, 77, 20, 2)))
            frame = bytes(12) + b"\x08\x00" + ip + struct.pack(">HHHH", 4000, 51820, 0, 0) + payload
            return (struct.pack("<IHHIIII", 0xA1B2C3D4, 2, 4, 0, 0, 262144, 1)
                    + struct.pack("<IIII", 0, 0, len(frame), len(frame)) + frame)

        self.assertEqual(peer.parse_capture(capture(0x4000)), [Datagram(True, 4000, b"abc", 31)])
        for flags in (0x2000, 0x0001):
            with self.assertRaisesRegex(CheckError, "fragmented"):
                peer.parse_capture(capture(flags))

    def test_tunnel_needs_prelude_order_and_all_echoes(self):
        for case in ("1", "2", "4", "11", "12", "13", "14"):
            peer.check(case, tunnel(case), KEY)
            self.refuses(case, tunnel(case)[1:], "missing")
            self.refuses(case, tunnel(case)[:-2], "1000 data packets")
        swapped = tunnel("2")
        swapped[0], swapped[1] = swapped[1], swapped[0]
        self.refuses("2", swapped, "i1 is missing")

    def test_full_size_must_fill_the_link_exactly(self):
        peer.check("3", tunnel("3", 1500), KEY)
        for size in (1499, 1501):
            self.refuses("3", tunnel("3", size), "largest IP packet")

    def test_no_wireguard_type_in_the_open(self):
        self.refuses("4", tunnel("4") + [client(b"\4\0\0\0" + bytes(60))], "starts with a WireGuard type")

    def test_rekey_must_come_from_the_server(self):
        settings = CASES["5"]
        start = [client(packet("initiation", settings)), server(packet("response", settings))]
        rekey = [server(packet("initiation", settings)), client(packet("response", settings)),
                 server(packet("data", settings, 16))]
        peer.check("5", start + rekey, KEY)
        self.refuses("5", start + rekey[2:], "started no handshake")
        self.refuses("5", start + rekey[:1], "did not answer")
        self.refuses("5", start + rekey[:2], "no data")

    def test_cookie_must_be_answered_with_mac2_under_load(self):
        settings = CASES["6"]
        first, second = (client(packet("initiation", settings, mac2=mac2)) for mac2 in (False, True))
        cookie, response = server(packet("cookie", settings)), server(packet("response", settings))
        flood = [client(packet("initiation", settings), FLOOD), server(packet("cookie", settings), FLOOD)]
        peer.check("6", flood + [first, cookie, second, response] + flood, KEY)
        self.refuses("6", flood + [first, cookie, second, response], "stopped asking")
        self.refuses("6", flood + [first, response] + flood, "handshake order")
        self.refuses("6", [first, cookie, first, response] + flood, "no mac2")
        self.refuses("6", [first, cookie, second, response, cookie] + flood, "one cookie reply")

    def test_refused_client_retries_without_an_answer(self):
        for case in ("7a", "7b"):
            settings = client_settings(case)
            peer.check(case, prelude(settings) * 2, KEY)
            self.refuses(case, prelude(settings), "did not retry")
            self.refuses(case, prelude(settings) * 2 + [server(b"x")], "server answered")
            self.refuses(case, prelude(settings) * 2 + [client(packet("data", settings))], "sent data")

    def test_idle_tunnel_must_go_quiet(self):
        settings = CASES["8"]
        empty, filled = packet("data", settings), packet("data", settings, 40)
        quiet = [client(packet("initiation", settings)), server(packet("response", settings)),
                 client(empty), client(filled), server(filled), client(empty)]
        peer.check("8", quiet, KEY)
        self.refuses("8", quiet + [server(filled), client(empty)], "one keepalive")
        self.refuses("8", quiet[:4] + [server(empty), client(empty)], "no zero filling")

    def test_capture_has_to_end_with_its_marker(self):
        end = client(peer.CAPTURE_END, FLOOD, marker=True)
        wire = tunnel("1")
        self.assertEqual(peer.complete([*wire, end]), wire)
        for datagrams in ([], wire, [*wire, end, server(b"late")], [client(peer.CAPTURE_END)]):
            with self.assertRaisesRegex(CheckError, "end with its marker"):
                peer.complete(datagrams)

    def test_nested_tunnel_sends_only_between_the_markers(self):
        settings = CASES["10"]
        port, up, down = (client(text, FLOOD, marker=True) for text in
                          (b"carrier port 5", b"carrier connected", b"carrier dropped"))
        wire = prelude(settings) + [server(packet("response", settings)), server(packet("data", settings))]
        peer.check("10", [port, up, *wire, down], KEY)
        self.refuses("10", [port, *wire, up, down], "before the carrier")
        self.refuses("10", [port, up, *wire, down, client(packet("data", settings))], "after the carrier")
        self.refuses("10", [port, up, *wire], "markers")
        self.refuses("10", [up, *wire, down], "port of the Mullvad carrier")
        self.refuses("10", [port, up, *wire, client(packet("data", settings), 6), down],
                     "1 packets left outside")

    def test_imported_nested_tunnel_needs_all_echoes_inside_the_carrier(self):
        port, up, down = (client(text, FLOOD, marker=True) for text in
                          (b"carrier port 5", b"carrier connected", b"carrier dropped"))
        wire = tunnel("17", 1380)
        peer.check("17", [port, up, *wire, down], KEY)
        self.refuses("17", [port, up, *tunnel("17", 1379), down], "largest IP packet")
        self.refuses("17", [port, up, *wire[:-6], *wire[-2:], down], "1000 data packets")
        self.refuses("17", [port, up, *wire, down, client(wire[-2].payload)], "after the carrier")
        self.refuses("17", [port, up, *wire, replace(wire[-2], port=6), down], "outside")

    def test_counts_what_leaves_after_each_stop(self):
        def mark(text):
            return client(text, FLOOD, marker=True)

        data = client(b"data")
        on, off, stopped, end = map(mark, (b"tunnel on", b"tunnel off", b"tunnel stopped",
                                           b"end of the stops"))
        start = [mark(b"carrier port 5")]
        stop = [on, *[data] * 64, server(b"data"), off, server(b"data"), stopped]
        for case in peer.STOP_CASES:
            good = peer.check(case, start + stop * 200 + [end], KEY)
            self.assertEqual(good, "stops=200 sent=12800 late=0")
            late = [on, *[data] * 64, off, data, data, stopped, data]
            self.refuses(case, start + stop * 198 + late * 2 + [end],
                         "6 packets left after the tunnel was off, in 2 of 200 stops, at most 3; 2 of")
            self.refuses(case, start + stop * 199 + [end], "expected 200 stops, not 199")
            self.refuses(case, start + stop * 200, "expected 200 stops")
            self.refuses(case, start + stop * 199 + [on, data, off, stopped, end], "idle")
            self.refuses(case, start + [data] + stop * 200 + [end], "state was carrier port 5")
            self.refuses(case, start + stop * 200 + [client(b"data", 6), end], "outside")

    def test_bursts_have_numbered_packets_and_are_sent_once(self):
        text = b"BURST" + struct.pack(">IHHH", 70000, 4, 5, 1200)
        packets = peer.burst(text)
        self.assertEqual([len(p) for p in packets], [4, 5, 1200])
        self.assertEqual([int.from_bytes(p[:4], "big") for p in packets], [70000, 70001, 70002])
        answered = set()
        self.assertEqual(peer.special_replies(text, answered), packets)
        self.assertEqual(peer.special_replies(text, answered), [])
        self.assertIsNone(peer.special_replies(b"echo 1", answered))

    def test_finds_the_client_in_the_state_of_the_server(self):
        state = "listen_port=51820\npublic_key=02\nendpoint=10.77.20.1:40123\nerrno=0\n\n"
        self.assertEqual(peer.client_endpoint(state), ("10.77.20.1", 40123))

    def test_look_alikes_need_enough_ambiguous_packets_and_damaged_handshakes(self):
        for case in peer.LOOK_ALIKE_CASES:
            settings = CASES[case]
            plain = server(packet("data", settings))
            similar = server(packet("response", settings))
            damaged = bytearray(packet("response", settings))
            start = settings.s[1] + peer.DAMAGE_OFFSET
            damaged[start:start + len(peer.DAMAGE)] = peer.DAMAGE
            damaged = server(bytes(damaged))
            wire = [plain] * 8000 + [similar] * 2000
            peer.check(case, [*wire, damaged, plain], KEY)
            self.refuses(case, [*wire, plain], "no damaged handshake")
            self.refuses(case, [*wire, damaged], "nothing after")
            self.refuses(case, [*wire[1:], damaged, plain], "10000 data packets")
            self.refuses(case, [plain] * 10000 + [damaged, plain], "look like another kind")


if __name__ == "__main__":
    unittest.main()
