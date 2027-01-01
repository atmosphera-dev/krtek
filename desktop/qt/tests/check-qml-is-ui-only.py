#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""QML only shows state and forwards what the user does. Everything else is C++."""
import re
import sys
from pathlib import Path

IMPORTS = {"QtQuick", "QtQuick.Effects", "QtQuick.Layouts", "QtQuick.Shapes", "QtQuick.Templates",
           "QtQuick.Window", "QtQml", "QtQml.Models"}
MODULE_IMPORTS = {"ui": IMPORTS, "app": IMPORTS | {"Krtek.Ui"}}
# The dialogs for a desktop without a portal for files.
FILE_IMPORTS = {name: {"QtQuick.Dialogs"}
                for name in ("AppFileDialog.qml", "OverridesFileDialog.qml", "OwnFileDialog.qml")}

FORBIDDEN = {
    "a loop or a decision with several steps": r"\b(for|while|do|switch|try|throw)\b\s*[({]",
    "work on lists": r"\.(map|filter|reduce|sort|find|findIndex|forEach|some|every|splice)\s*\(",
    "work on texts": r"\.(split|replace|replaceAll|match|localeCompare|substring|slice)\s*\(",
    "parsing or time": r"\b(JSON|RegExp|Date|parseInt|parseFloat)\b",
    "network or links": r"\b(XMLHttpRequest|WebSocket|fetch|openUrlExternally)\b",
    "Qt's translation instead of Tr": r"\b(qsTr|qsTrId|qsTranslate)\b",
    "output": r"\bconsole\b",
}
COMMENT = r"//[^\n]*|/\*.*?\*/"
TEXT = r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|`(?:\\.|[^`\\])*`'


def without_comments_and_texts(source):
    def blank(match):
        return re.sub(r"[^\n]", " ", match.group())
    return re.sub(f"{TEXT}|{COMMENT}", blank, source, flags=re.DOTALL)


def problems(source, allowed_imports):
    code = without_comments_and_texts(source)
    # A template text can hold code, and a script file can hold anything.
    if "`" in re.sub(COMMENT, "", source, flags=re.DOTALL):
        yield 1, "a template text, build it in C++"
    for number, line in enumerate(code.splitlines(), 1):
        words = line.split()
        if words[:1] == ["import"] and (len(words) < 2 or words[1] not in allowed_imports):
            yield number, "an import that is not in the list of this check"
    # Over the whole file, because a bracket can be on the next line.
    for what, pattern in FORBIDDEN.items():
        for match in re.finditer(pattern, code):
            yield code.count("\n", 0, match.start()) + 1, what


def check(root):
    found = 0
    for module, imports in MODULE_IMPORTS.items():
        files = sorted((root / module).rglob("*.qml"))
        if not files:
            sys.exit(f"No QML files in {root / module}")
        for path in files:
            for number, what in problems(path.read_text(), imports | FILE_IMPORTS.get(path.name, set())):
                print(f"{path}:{number}: QML must not have {what}")
                found += 1
        for path in sorted((root / module).rglob("*.js")):
            print(f"{path}: QML must not have script files")
            found += 1
    return found


def self_test():
    allowed = """
import QtQuick
import Krtek.Ui // for the theme
Item {
    // for (every row) JSON
    property string text: "for (a) { Date }"
    visible: page.shown && !page.busy
    onClicked: page.connect()
}
"""
    assert not list(problems(allowed, MODULE_IMPORTS["app"]))
    assert list(problems(allowed, MODULE_IMPORTS["ui"])), "Krtek.Ui must not import the app"
    for code in ("import Krtek.Service", 'import "rules.js" as Rules', "for (const a of b) {}",
                 "text: names.map(name)", "text: name.split(x)", "text: new Date()",
                 "text: qsTr(name)", "text: `${a}`", "onClicked: Qt.openUrlExternally(url)",
                 "x: { switch (a) {} }", "for\n  (const a of b) {}", "text: names.map\n(name)"):
        assert list(problems(code, IMPORTS)), code
    assert [line for line, _ in problems("Item {\n    x: names\n        .map\n(y)\n}", IMPORTS)] == [3]


if __name__ == "__main__":
    if sys.argv[1] == "--self-test":
        self_test()
    else:
        sys.exit(1 if check(Path(sys.argv[1])) else 0)
