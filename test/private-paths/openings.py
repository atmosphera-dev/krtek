#!/usr/bin/env python3
"""openings.py JSON: stands in for the hook in Mullvad's firewall, for the crate's openings."""

import json
import sys
import time

import native
from client import insert_openings, to


def rules(openings):
    """What Mullvad's table has to accept, by name."""
    interface, carrier, found = openings["interface"], openings["carrier"], {}
    if interface:
        for chain in ("output", "forward"):
            found[f"home-{chain}-out"] = f'{chain} oifname "{interface}"'
        for chain in ("input", "forward"):
            found[f"home-{chain}-in"] = f'{chain} iifname "{interface}" ct state established,related'
    if carrier:
        address, port = carrier["address"], carrier["port"]
        found["carrier-out"] = f"output {to(address)} udp dport {port} meta mark {carrier['mark']}"
        found["carrier-in"] = f"input {to(address, 'saddr')} udp sport {port} ct state established"
    return found


def main():
    native.OPENINGS.write_text(sys.argv[1])
    wanted = rules(json.loads(sys.argv[1]))
    for _ in range(20):
        try:
            return insert_openings(wanted)
        except RuntimeError:  # Mullvad replaced its table underneath.
            time.sleep(0.05)
    sys.exit("Mullvad's table keeps changing")


if __name__ == "__main__":
    main()
