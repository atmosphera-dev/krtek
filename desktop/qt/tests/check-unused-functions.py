#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Every function of core and service is used by the program. A use in a test doesn't count.

What the app offers to QML is not checked: cppcheck can't see those uses.
"""
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

CHECKED = ("core", "service")
PROGRAM = (*CHECKED, "ui", "app")


def read_allowlist(path):
    names = set()
    for line in path.read_text().splitlines():
        name, _, reason = line.partition("#")
        if name.strip():
            if not reason.strip():
                sys.exit(f"{path}: {name.strip()} needs a reason")
            names.add(name.strip())
    return names


def unused_functions(root):
    """The unused functions as "core/file.cpp:name"."""
    sources = [str(path.relative_to(root)) for folder in PROGRAM
               for path in sorted((root / folder).rglob("*.cpp"))]
    result = subprocess.run(
        ["cppcheck", "--enable=unusedFunction", "--library=qt", "--std=c++20", "--language=c++",
         "--quiet", "--xml", *sources],
        cwd=root, capture_output=True, text=True, check=False)
    if result.returncode:
        sys.exit(result.stdout + result.stderr)
    unused = set()
    for error in ET.fromstring(result.stderr).iter("error"):
        location = error.find("location")
        if error.get("id") == "unusedFunction":
            name = re.search(r"'([^']+)'", error.get("msg")).group(1)
            if location.get("file").split("/")[0] in CHECKED:
                unused.add(f"{location.get('file')}:{name}")
        elif error.get("severity") == "error":
            sys.exit(f"cppcheck can't read {location.get('file')}: {error.get('msg')}")
    return unused


def check(root, allowlist):
    unused = unused_functions(root)
    for name in sorted(unused - allowlist):
        print(f"{name} is not used by the program")
    for name in sorted(allowlist - unused):
        print(f"{name} is in the allowlist, but is used or gone")
    return unused == allowlist


def self_test():
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        for name in (*PROGRAM, "tests"):
            (root / name).mkdir()
        (root / "core/a.cpp").write_text(
            "int unused() { return 1; }\nint onlyTested() { return 2; }\n"
            "int used() { return 3; }\n"
            "struct Api { int member(); };\nint Api::member() { return 4; }\n")
        (root / "app/main.cpp").write_text("int used();\nint main() { return used(); }\n")
        (root / "tests/a.cpp").write_text(
            "int onlyTested();\nint test() { return onlyTested(); }\n")
        expected = {"core/a.cpp:unused", "core/a.cpp:onlyTested", "core/a.cpp:member"}
        assert unused_functions(root) == expected, unused_functions(root)
        assert check(root, expected)
        assert not check(root, expected | {"core/a.cpp:used"}), "an old entry has to go"


if __name__ == "__main__":
    if sys.argv[1] == "--self-test":
        self_test()
    else:
        directory = Path(sys.argv[1])
        names = read_allowlist(directory / "tests/unused-functions.allowlist")
        sys.exit(0 if check(directory, names) else 1)
