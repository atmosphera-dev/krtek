#!/usr/bin/env python3
"""Refuses to touch a machine that is not a prepared, disposable VM.

guard.py check     may this machine run the tests?
guard.py prepare   may setup.sh prepare this machine? Changes nothing.
guard.py mark      write the marker, as root, at the end of setup.sh

The tests delete a firewall table and a tunnel by Mullvad's names. On a machine
that really uses Mullvad, that would remove its protection.
"""

import os
import pathlib
import subprocess
import sys

MARKER = "etc/krtek-private-paths-vm"
# Any of these means that somebody uses the VPN here.
INSTALLED = (
    "opt/Mullvad VPN", "opt/Krtek", "etc/mullvad-vpn", "etc/krtek", "var/cache/mullvad-vpn",
    "usr/bin/mullvad", "usr/bin/mullvad-daemon", "usr/bin/krtek-daemon",
    "usr/lib/systemd/system/mullvad-daemon.service", "etc/systemd/system/mullvad-daemon.service",
)
WORK = pathlib.Path(os.environ.get("PP_WORK", "/home/tester/work/private-paths"))
BIN = pathlib.Path(os.environ.get("PP_BIN", "/home/tester/work/bin"))


def output(command):
    return subprocess.run(command, shell=True, text=True, capture_output=True, check=False).stdout.strip()


def foreign_daemons(proc="/proc", ours=BIN):
    """Running VPN daemons that the tests did not start."""
    found = []
    for process in pathlib.Path(proc).iterdir():
        try:
            program = pathlib.Path(os.readlink(process / "exe"))
        except OSError:
            continue
        if program.name.startswith(("mullvad-daemon", "krtek-daemon")) and ours not in program.parents:
            found.append(str(program))
    return found


def facts(root="/"):
    """What the decision rests on. Reads only."""
    root = pathlib.Path(root)
    marker = root / MARKER
    boot = (root / "proc/sys/kernel/random/boot_id").read_text().strip()
    running = WORK / "state/running"
    device = WORK / "daemon/settings/device.json"
    return {
        "vm": output("systemd-detect-virt --vm"),
        "container": output("systemd-detect-virt --container"),
        "machine": (root / "etc/machine-id").read_text().strip(),
        "marker": marker.read_text().strip() if marker.exists() else "",
        "installed": [name for name in INSTALLED if (root / name).exists()],
        "daemons": foreign_daemons(),
        "account": device.exists() and "logged_in" in device.read_text(),
        "mullvad_active": pathlib.Path("/sys/class/net/wg0-mullvad").exists() or "inet mullvad" in output("nft list tables"),
        "ours": running.exists() and running.read_text().strip() == boot,
    }


def objections(found, need_marker=True):
    """Why this machine must be left alone; empty when it may be used."""
    reasons = []
    if found["vm"] in ("", "none") or found["container"] not in ("", "none"):
        reasons.append("this is not a virtual machine")
    if found["installed"]:
        reasons.append(f"a VPN is installed here: {', '.join(found['installed'])}")
    if found["daemons"]:
        reasons.append(f"a VPN daemon is running here: {', '.join(found['daemons'])}")
    if found["account"]:
        reasons.append("the test daemon is logged in to an account")
    if found["mullvad_active"] and not found["ours"]:
        reasons.append("Mullvad's tunnel or firewall is active and the tests did not start it")
    if need_marker and (not found["marker"] or found["marker"] != found["machine"]):
        reasons.append("setup.sh did not prepare this machine")
    return reasons


def require(need_marker=True):
    """Stop the program unless this machine may be used."""
    if os.geteuid() != 0 and need_marker:
        sys.exit("Run this as root in the prepared VM.")
    reasons = objections(facts(), need_marker)
    if reasons:
        sys.exit("Refusing to run, nothing was changed:\n" + "\n".join(f"- {reason}" for reason in reasons))


def main():
    action = sys.argv[1]
    require(need_marker=action == "check")
    if action == "mark":
        path = pathlib.Path("/", MARKER)
        path.write_text(pathlib.Path("/etc/machine-id").read_text())


if __name__ == "__main__":
    main()
