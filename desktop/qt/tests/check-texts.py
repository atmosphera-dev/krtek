#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Every text of the program is in messages.pot, with its context, or in new-texts.txt.

C++ makes a text with translatable(context, id) or translatablePlural(context, one, many), QML with
Tr.now.text, Tr.now.plural or Tr.now.styled. Context and text have to be written out there.
new-texts.txt has one text per line, with a tab between context, text and plural.
"""
import re
import sys
from pathlib import Path

PROGRAM = ("core", "service", "ui", "app")
# Call, and how many of its arguments make the text.
CPP = {r"\btranslatable": 2, r"\btranslatablePlural": 3}
QML = {r"\bTr\s*\.\s*now\s*\.\s*(?:text|styled)": 2, r"\bTr\s*\.\s*now\s*\.\s*plural": 3}
# The functions themselves.
DEFINITIONS = {"core/catalog-message.h"}
# Names are the same in every language.
NOT_TRANSLATED = {"Krtek", "Mullvad", "WireGuard", "XXXX-XXXX-XXXX-XXXX", "home.arpa"}

STRING = re.compile(r'"((?:\\.|[^"\\\n])*)"')
COMMENT_OR_STRING = re.compile(r'"(?:\\.|[^"\\\n])*"|//[^\n]*|/\*.*?\*/', re.DOTALL)
SHOWN = re.compile(r'\b(text|title|subtitle|label|placeholder\w*|name|description)\s*:\s*' + STRING.pattern)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r"}


def unescaped(text):
    return re.sub(r"\\(.)", lambda match: ESCAPES.get(match.group(1), match.group(1)), text)


def read_po(source):
    """The texts as (context, id, plural or None)."""
    texts, entry, keyword = set(), {}, None

    def finish():
        if entry.get("msgid"):
            texts.add((entry.get("msgctxt", ""), entry["msgid"], entry.get("msgid_plural")))
        entry.clear()

    for line in map(str.strip, source.splitlines()):
        match = re.fullmatch(r'(?:(msg\w+(?:\[\d\])?)\s+)?"(.*)"', line)
        if not match:
            continue
        if match.group(1):
            keyword = match.group(1)
            if keyword in ("msgctxt", "msgid") and any(key.startswith("msgstr") for key in entry):
                finish()
            entry[keyword] = ""
        entry[keyword] += unescaped(match.group(2))
    finish()
    return texts


def without_comments(source):
    def blank(match):
        text = match.group()
        return text if text.startswith('"') else re.sub(r"[^\n]", " ", text)
    return COMMENT_OR_STRING.sub(blank, source)


def written_out(source, position, count, joint):
    """The first `count` arguments, or None when one of them isn't a plain text."""
    arguments = []
    for number in range(count):
        parts = []
        while match := re.compile(r"\s*" + (joint if parts else "") + STRING.pattern).match(source, position):
            parts.append(unescaped(match.group(1)))
            position = match.end()
        end = re.compile(r"\s*,").match(source, position)
        if not parts or (not end and number < count - 1):
            return None
        if not end and not re.compile(r"\s*\)").match(source, position):
            return None
        arguments.append("".join(parts))
        position = end.end() if end else position
    return arguments


def used_texts(source, is_qml):
    """Yields the line and the text, or None for one that is not written out."""
    code = without_comments(source)
    for call, count in (QML if is_qml else CPP).items():
        for match in re.finditer(call + r"\s*\(", code):
            arguments = written_out(code, match.end(), count, r"\+\s*" if is_qml else "")
            yield (code.count("\n", 0, match.start()) + 1,
                   arguments and (*arguments, *[None] * (3 - count)))


def untranslated(source):
    """Texts in QML that are shown as they are."""
    code = without_comments(source)
    for match in SHOWN.finditer(code):
        if re.search(r"[A-Za-z]{2}", match.group(2)) and match.group(2) not in NOT_TRANSLATED:
            yield code.count("\n", 0, match.start()) + 1, match.group(2)


def read_new_texts(path):
    texts = set()
    for line in path.read_text().splitlines():
        if line and not line.startswith("#"):
            fields = [unescaped(field) for field in line.split("\t")]
            texts.add((*fields, *[None] * (3 - len(fields))))
    return texts


def shown(text):
    return " | ".join(part.replace("\n", "\\n") for part in text if part is not None)


def check(root, known, new):
    used, problems = set(), []
    for path in sorted(path for folder in PROGRAM for path in (root / folder).rglob("*")
                       if path.suffix in (".cpp", ".h", ".qml")):
        name = str(path.relative_to(root))
        if name in DEFINITIONS:
            continue
        source = path.read_text()
        for line, text in used_texts(source, path.suffix == ".qml"):
            if text is None:
                problems.append(f"{name}:{line}: context and text have to be written out")
                continue
            used.add(text)
            if text not in known and text not in new:
                problems.append(f"{name}:{line}: not in messages.pot: {shown(text)}")
        if path.suffix == ".qml":
            problems += [f"{name}:{line}: use Tr for this text: {text}"
                         for line, text in untranslated(source)]
    problems += [f"new-texts.txt: is in messages.pot: {shown(text)}" for text in new & known]
    problems += [f"new-texts.txt: is not used: {shown(text)}" for text in new - used]
    return problems


def self_test():
    known = read_po('msgid ""\nmsgstr "Header: x\\n"\n\n#. note\nmsgctxt "home"\nmsgid "Con"\n'
                    '"nected"\nmsgstr ""\nmsgid "Two\\n\\"lines\\""\nmsgstr ""\n\nmsgid "%d day"\n'
                    'msgid_plural "%d days"\nmsgstr[0] ""\nmsgstr[1] ""\n')
    assert known == {("home", "Connected", None), ("", 'Two\n"lines"', None),
                     ("", "%d day", "%d days")}, known

    def texts(source, is_qml=False):
        return [text for _, text in used_texts(source, is_qml)]

    assert texts('translatable("home", "Con"\n    "nected"); translatable("",\n"b // c")') == [
        ("home", "Connected", None), ("", "b // c", None)]
    assert texts('// translatable("a", "b")\ntranslatablePlural("", "%d day", "%d days")') == [
        ("", "%d day", "%d days")]
    assert texts("translatable(context, id)") == [None]
    assert texts('translatable("a", first ? "b" : "c")') == [None]
    assert texts('text: Tr.now.text("home", "Con" + "nected", { x: 1 })', True) == [
        ("home", "Connected", None)]
    assert texts('text: Tr.now.styled("a", "b") + Tr.now.plural("", "c", "d", 2)', True) == [
        ("a", "b", None), ("", "c", "d")]
    assert texts('Tr.now.text("a", on ? "b" : "c")', True) == [None]
    assert [text for _, text in untranslated(
        'title: "Krtek"; text: "Hello"; name: "x"; // text: "No"\nstate: "on"')] == ["Hello"]


if __name__ == "__main__":
    if sys.argv[1] == "--self-test":
        self_test()
    else:
        directory = Path(sys.argv[1])
        pot = directory / "../packages/mullvad-vpn/locales/messages.pot"
        found = check(directory, read_po(pot.read_text()),
                      read_new_texts(directory / "tests/new-texts.txt"))
        print("\n".join(found))
        sys.exit(1 if found else 0)
