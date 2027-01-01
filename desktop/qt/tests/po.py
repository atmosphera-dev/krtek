# SPDX-License-Identifier: GPL-3.0-or-later
"""Reads gettext files, for the checks of texts and translations."""
import re

ESCAPES = {"n": "\n", "t": "\t", "r": "\r"}


def unescaped(text):
    return re.sub(r"\\(.)", lambda match: ESCAPES.get(match.group(1), match.group(1)), text)


def entries(source):
    """Each entry as {"msgctxt": ..., "msgid": ..., "msgstr[0]": ...}, the header too."""
    entry, keyword = {}, None
    for line in map(str.strip, source.splitlines()):
        match = re.fullmatch(r'(?:(msg\w+(?:\[\d\])?)\s+)?"(.*)"', line)
        if not match:
            continue
        if match.group(1):
            keyword = match.group(1)
            if keyword in ("msgctxt", "msgid") and any(key.startswith("msgstr") for key in entry):
                yield entry
                entry = {}
            entry[keyword] = ""
        entry[keyword] += unescaped(match.group(2))
    if entry:
        yield entry


def forms(entry):
    return [text for key, text in entry.items() if key.startswith("msgstr")]


def header_field(header, name):
    return next((line.split(":", 1)[1].strip() for line in header.splitlines()
                 if line.startswith(name + ":")), None)


def form_count(rule):
    """How many forms a rule for plurals has, such as "nplurals=2; plural=(n != 1);"."""
    return int(re.search(r"nplurals=(\d+)", rule).group(1))


def read_po(source):
    """The texts as (context, id, plural or None)."""
    return {(entry.get("msgctxt", ""), entry["msgid"], entry.get("msgid_plural"))
            for entry in entries(source) if entry.get("msgid")}


def read_translations(path):
    """The forms of each text, by (context, id). Nothing when there is no file."""
    source = path.read_text() if path.exists() else ""
    return {(entry.get("msgctxt", ""), entry["msgid"]): forms(entry)
            for entry in entries(source) if entry.get("msgid")}


def languages(folder):
    return sorted(path.name for path in folder.iterdir() if path.is_dir())


def self_test():
    source = ('msgid ""\nmsgstr "Header: x\\n"\n\n#. note\nmsgctxt "home"\nmsgid "Con"\n'
              '"nected"\nmsgstr ""\nmsgid "Two\\n\\"lines\\""\nmsgstr ""\n\nmsgid "%d day"\n'
              'msgid_plural "%d days"\nmsgstr[0] "%d Tag"\nmsgstr[1] "%d Tage"\n')
    known = read_po(source)
    assert known == {("home", "Connected", None), ("", 'Two\n"lines"', None),
                     ("", "%d day", "%d days")}, known
    assert [forms(entry) for entry in entries(source)] == [
        ["Header: x\n"], [""], [""], ["%d Tag", "%d Tage"]]
    assert header_field("A: b\nPlural-Forms: nplurals=4; plural=0;\n", "Plural-Forms") == "nplurals=4; plural=0;"
    assert header_field("A: b\n", "Plural-Forms") is None
    assert form_count("nplurals=4; plural=0;") == 4
