#!/usr/bin/env python3
"""Validate Android source XML and format only resources without Android text."""

import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
from xml.etree import ElementTree


ANDROID_ROOT = Path(__file__).resolve().parents[1]
TEXT_TAGS = {"string", "plurals", "string-array"}
TIDY = [
    "tidy", "-xml", "-i", "-w", "100", "-utf8", "--quiet", "yes",
    "--indent-attributes", "yes", "--indent-spaces", "4", "--literal-attributes", "yes",
]


def source_xml_paths(root):
    for directory, subdirectories, files in os.walk(root):
        subdirectories[:] = sorted(
            name for name in subdirectories if name != "build" and not name.startswith(".")
        )
        path = Path(directory)
        if "src" in path.relative_to(root).parts:
            yield from (path / name for name in sorted(files) if name.endswith(".xml"))


def contains_android_text(path, root):
    return path.parent.name.startswith("values") and any(
        element.tag in TEXT_TAGS
        or (element.tag == "item" and element.get("type") == "string")
        for element in root.iter()
    )


def format_xml(path, original):
    root = ElementTree.fromstring(original)
    if contains_android_text(path, root):
        return original

    result = subprocess.run(TIDY, input=original, capture_output=True, timeout=60)
    # Tidy reports warnings with status 1 and errors with status 2.
    if result.returncode not in (0, 1) or not result.stdout.strip():
        diagnostic = result.stderr.decode(errors="replace").strip()
        raise ValueError(f"Tidy failed (exit {result.returncode}): {diagnostic or 'empty output'}")

    formatted = re.sub(rb"[ \t]+(?=\r?$)", b"", result.stdout, flags=re.MULTILINE)
    ElementTree.fromstring(formatted)
    return formatted


def changed_paths(root, base):
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", f"{base}^{{commit}}"], cwd=root
    ).decode().strip()

    def git_paths(*args):
        output = subprocess.check_output(["git", *args, "--", "."], cwd=root)
        return {root / os.fsdecode(name) for name in output.split(b"\0") if name}

    return git_paths("diff", "--relative", "--no-renames", "--name-only", "-z", commit) | git_paths(
        "ls-files", "--others", "--exclude-standard", "-z"
    )


def process_paths(paths, *, check, changed):
    failed = False
    for path in paths:
        try:
            original = path.read_bytes()
            formatted = format_xml(path, original)
            if formatted == original:
                continue
            if not check:
                path.write_bytes(formatted)
            elif changed is None or path in changed:
                print(f"{path}: XML needs formatting", file=sys.stderr)
                failed = True
        except (OSError, ValueError, ElementTree.ParseError, subprocess.SubprocessError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            failed = True
    return int(failed)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=("format", "formatAndCheckDiff"))
    parser.add_argument("--base", help="only flag formatting drift in files changed from this Git ref")
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_intermixed_args()
    if args.base and args.command != "formatAndCheckDiff":
        parser.error("--base requires formatAndCheckDiff")

    paths = [Path(os.path.abspath(path)) for path in args.paths] or source_xml_paths(ANDROID_ROOT)
    try:
        changed = changed_paths(ANDROID_ROOT, args.base) if args.base else None
    except subprocess.SubprocessError as error:
        parser.exit(1, f"Cannot resolve XML comparison base: {error}\n")
    return process_paths(paths, check=args.command == "formatAndCheckDiff", changed=changed)


if __name__ == "__main__":
    sys.exit(main())
