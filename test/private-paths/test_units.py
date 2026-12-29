#!/usr/bin/env python3
"""Quick tests of the logic that needs no network: python3 test_units.py"""

import pathlib
import tempfile
import unittest

import forwarder
import guard
import nl80211
import node

GOOD = {
    "vm": "kvm", "container": "none", "machine": "abc", "marker": "abc", "installed": [], "daemons": [],
    "account": False, "mullvad_active": False, "ours": False,
}


class Guard(unittest.TestCase):
    def test_accepts_only_the_prepared_vm(self):
        self.assertEqual(guard.objections(GOOD), [])

    def test_each_reason_is_enough_to_refuse(self):
        for change in (
            {"vm": "none"}, {"vm": ""}, {"container": "podman"}, {"marker": ""}, {"marker": "another machine"},
            {"installed": ["etc/mullvad-vpn"]}, {"daemons": ["/usr/bin/mullvad-daemon"]}, {"account": True},
            {"mullvad_active": True},
        ):
            self.assertEqual(len(guard.objections({**GOOD, **change})), 1, change)

    def test_leftovers_of_an_interrupted_run_may_be_cleaned(self):
        self.assertEqual(guard.objections({**GOOD, "mullvad_active": True, "ours": True}), [])

    def test_setup_needs_no_marker_but_everything_else(self):
        self.assertEqual(guard.objections({**GOOD, "marker": ""}, need_marker=False), [])
        self.assertTrue(guard.objections({**GOOD, "installed": ["opt/Mullvad VPN"]}, need_marker=False))

    def test_finds_a_foreign_daemon(self):
        with tempfile.TemporaryDirectory() as folder:
            for pid, program in (("1", "/usr/bin/mullvad-daemon"), ("2", "/work/bin/mullvad-daemon"), ("3", "/bin/sh")):
                (pathlib.Path(folder) / pid).mkdir()
                (pathlib.Path(folder) / pid / "exe").symlink_to(program)
            self.assertEqual(guard.foreign_daemons(folder, pathlib.Path("/work/bin")), ["/usr/bin/mullvad-daemon"])


class Names(unittest.TestCase):
    def test_a_domain_covers_itself_and_what_is_below(self):
        for name, listed in (("corp.home", True), ("a.corp.home", True), ("xcorp.home", False), ("home", False)):
            self.assertEqual(forwarder.is_listed(name, ["corp.home"]), listed, name)


class Witness(unittest.TestCase):
    def test_reads_the_refused_port_only_from_an_unreachable(self):
        quoted = bytes([0x45, 0, 0, 40, 0, 0, 0, 0, 64, 17]) + bytes(10) + b"\0\x43\0\x44" + bytes(8)
        self.assertEqual(node.refused_port(1, b"\3\3" + bytes(6) + quoted), 68)
        self.assertIsNone(node.refused_port(1, b"\x08\0" + bytes(6) + quoted))
        self.assertIsNone(node.refused_port(17, b"\3\3" + bytes(6) + quoted))


class Netlink(unittest.TestCase):
    def test_attributes_read_back(self):
        data = nl80211.attribute(4, b"wlan0\0") + nl80211.attribute(3, b"\1\0\0\0")
        self.assertEqual(nl80211.attributes(data), {4: b"wlan0\0", 3: b"\1\0\0\0"})


if __name__ == "__main__":
    unittest.main()
