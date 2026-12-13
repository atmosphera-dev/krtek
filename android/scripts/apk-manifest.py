"""Validate apkanalyzer's printed manifest without text/attribute-order matching."""

import sys
import xml.etree.ElementTree as ET


ANDROID = "{http://schemas.android.com/apk/res/android}"
RUNNER = "androidx.test.runner.AndroidJUnitRunner"


def validate_manifest(xml, expected_package, expected_target=""):
    root = ET.fromstring(xml)
    if root.tag != "manifest" or root.get("package") != expected_package:
        raise ValueError(f"Printed manifest package must be {expected_package}")
    if expected_target:
        instrumentation = [
            entry for entry in root.findall("instrumentation")
            if entry.get(ANDROID + "name") == RUNNER
        ]
        if not instrumentation:
            raise ValueError(f"Instrumentation runner must be {RUNNER}")
        if any(entry.get(ANDROID + "targetPackage") != expected_target for entry in instrumentation):
            raise ValueError(f"Instrumentation must target {expected_target}")


def main():
    try:
        validate_manifest(sys.stdin.read(), sys.argv[1], sys.argv[2])
    except (ET.ParseError, ValueError) as error:
        print(f"Error: Invalid APK manifest: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
