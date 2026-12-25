#!/usr/bin/env python3
"""run.py all | up | down | QUESTION..."""

import importlib
import pathlib
import signal
import sys
import time

import guard
import net
from check import run_question
from client import Mullvad

MODULES = {int(path.name[1:3]): path.stem for path in pathlib.Path(__file__).parent.glob("q[0-9][0-9]_*.py")}


def main():
    guard.require()
    # A lost SSH session or a stopped unit still has to run the cleanup below.
    for number in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, lambda received, _: sys.exit(128 + received))
    wanted = sys.argv[1:]
    if wanted in (["up"], ["down"]):
        getattr(net, wanted[0])()
        return 0
    questions = sorted(MODULES) if wanted == ["all"] else [int(number) for number in wanted]
    if not questions:
        print(__doc__)
        return 2
    folder = net.WORK / "evidence" / time.strftime("%Y-%m-%d_%H%M%S")
    folder.mkdir(parents=True)
    net.down()
    for log in net.LOGS.glob("*.jsonl"):
        log.unlink()
    results = []
    try:
        net.up()
        mullvad = Mullvad()
        mullvad.start()
        for number in questions:
            results.append(run_question(importlib.import_module(MODULES[number]), folder, mullvad))
        mullvad.stop()
        print(f"\nconnects Mullvad ended in its error state: {mullvad.failed_connects}")
    finally:
        net.sh(f"journalctl -u pp-daemon --since -3h --no-pager > {folder}/daemon.log", check=False)
        net.down()
        net.sh(f"cp {net.LOGS}/*.jsonl {folder}/ && gzip -f {folder}/*.jsonl {folder}/daemon.log", check=False)
        net.sh(f"chown -R --reference={net.WORK.parent} {net.WORK}", check=False)
    print()
    for report, path in results:
        print(f"Q{report.question:<2} {report.verdict():<11} {report.title:<40} {path}")
    return 0 if all(report.verdict() != "FAIL" for report, _ in results) else 1


if __name__ == "__main__":
    sys.exit(main())
