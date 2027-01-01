#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Every text of the program is in messages.pot, with its context, or in new-texts.txt.

C++ makes a text with translatable(context, id) or translatablePlural(context, one, many), QML with
Tr.now.text, Tr.now.plural or Tr.now.styled. Context and text have to be written out there.
new-texts.txt has one text per line, with a tab between context, text and plural.
Every text has a translation in every language, in the shared catalog or in the app's own one in
locales/, which has nothing that the program doesn't use.
"""
import re
import sys
from pathlib import Path

import po
from po import languages, read_po, read_translations, unescaped

PROGRAM = ("core", "service", "ui", "app")
# Call, and how many of its arguments make the text.
CPP = {r"\btranslatable": 2, r"\btranslatablePlural": 3}
QML = {r"\bTr\s*\.\s*now\s*\.\s*(?:text|styled)": 2, r"\bTr\s*\.\s*now\s*\.\s*plural": 3}
# The functions themselves.
DEFINITIONS = {"core/catalog-message.h"}
# Names are the same in every language.
NOT_TRANSLATED = {"Krtek", "Mullvad", "WireGuard", "XXXX-XXXX-XXXX-XXXX", "home.arpa"}

STRING = re.compile(r'"((?:\\.|[^"\\\n])*)"')
# QML has both kinds of quotes. In C++ the other one is for single letters.
QML_STRING = re.compile(r'''(?:"((?:\\.|[^"\\\n])*)"|'((?:\\.|[^'\\\n])*)')''')
COMMENT = r"//[^\n]*|/\*.*?\*/"
SHOWN = re.compile(r"\b(?:text|title|subtitle|label|placeholder\w*|name|description)\s*:")
TRANSLATED = re.compile(r"\bTr\s*\.\s*now\s*\.\s*\w+\s*\((?:\s*[,+]?\s*" + QML_STRING.pattern + ")*")
COMPARED = re.compile(r"[=!]==?\s*$")
COMPARES = re.compile(r"\s*[=!]==?")
# At the end of a line or at the start of the next one: the value isn't complete yet.
GOES_ON = tuple("?:+&|=<>(,.")
# A list can come after these.
KEYWORDS = {"return", "case", "in", "of", "typeof"}


def blank(match):
    return re.sub(r"[^\n]", " ", match.group())


def content(match):
    """What is between the quotes, of either kind."""
    return unescaped(next(group for group in match.groups() if group is not None))


def without_comments(source, string):
    def blank_comment(match):
        return match.group() if match.group().startswith(('"', "'")) else blank(match)
    return re.sub(f"{string.pattern}|{COMMENT}", blank_comment, source, flags=re.DOTALL)


def written_out(source, position, count, string, joint):
    """The first `count` arguments, or None when one of them isn't a plain text."""
    arguments = []
    for number in range(count):
        parts = []
        while match := re.compile(r"\s*" + (joint if parts else "") + string.pattern).match(source, position):
            parts.append(content(match))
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
    string = QML_STRING if is_qml else STRING
    code = without_comments(source, string)
    for call, count in (QML if is_qml else CPP).items():
        for match in re.finditer(call + r"\s*\(", code):
            arguments = written_out(code, match.end(), count, string, r"\+\s*" if is_qml else "")
            yield (code.count("\n", 0, match.start()) + 1,
                   arguments and (*arguments, *[None] * (3 - count)))


def end_of_value(code, position):
    """Where the value of a property ends: with its line, unless something is still open there."""
    depth, last = 0, ":"
    while position < len(code):
        letter = code[position]
        if text := QML_STRING.match(code, position):
            position, last = text.end(), letter
            continue
        if letter in "([{":
            depth += 1
        elif letter in ")]}":
            depth -= 1
        ends = letter in ";," or (letter == "\n" and last not in GOES_ON
                                  and not code[position:].lstrip().startswith(GOES_ON))
        if depth < 0 or (depth == 0 and ends):
            break
        last = last if letter.isspace() else letter
        position += 1
    return position


def is_lookup_key(code, start, position):
    """Whether this place in a value is between the brackets of `labels["cancel"]`, not of a list."""
    lookups, before = [], ""
    while start < position:
        if text := QML_STRING.match(code, start):
            start, before = text.end(), '"'
            continue
        letter = code[start]
        if letter == "[":
            follows_value = re.search(r"[\w$)\]]$", before) and before not in KEYWORDS
            lookups.append(bool(follows_value))
        elif letter == "]" and lookups:
            lookups.pop()
        if word := re.compile(r"[\w$]+").match(code, start):
            start, before = word.end(), word.group()
            continue
        before = before if letter.isspace() else letter
        start += 1
    return any(lookups)


def untranslated(source):
    """Texts in QML that are shown as they are."""
    code = TRANSLATED.sub(blank, without_comments(source, QML_STRING))
    found = {}
    for shown_value in SHOWN.finditer(code):
        end = end_of_value(code, shown_value.end())
        for match in QML_STRING.finditer(code, shown_value.end(), end):
            text = content(match)
            is_compared = (COMPARED.search(code, 0, match.start())
                           or COMPARES.match(code, match.end()))
            if (re.search(r"[A-Za-z]{2}", text) and text not in NOT_TRANSLATED and not is_compared
                    and not is_lookup_key(code, shown_value.end(), match.start())):
                found[match.start()] = text
    for position, text in sorted(found.items()):
        yield code.count("\n", 0, position) + 1, text


def read_new_texts(path):
    texts = set()
    for line in path.read_text().splitlines():
        if line and not line.startswith("#"):
            fields = [unescaped(field) for field in line.split("\t")]
            texts.add((*fields, *[None] * (3 - len(fields))))
    return texts


def check_translations(own, shared, used):
    """`own` and `shared` have the translations of each language."""
    problems, keys = [], {text[:2] for text in used}
    for language, translated in sorted(own.items()):
        name = f"locales/{language}/krtek.po"
        others = shared[language]
        problems += [f"{name}: has no translation: {shown(text)}" for text in sorted(used, key=shown)
                     if not any(translated.get(text[:2], ())) and not any(others.get(text[:2], ()))]
        problems += [f"{name}: is not used: {shown(key)}" for key in sorted(translated.keys() - keys)]
    return problems


def shown(text):
    return " | ".join(part.replace("\n", "\\n") for part in text if part is not None)


def check(root, known, new, own, shared):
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
    return problems + check_translations(own, shared, used)


def self_test():
    po.self_test()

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
    assert texts("text: Tr.now.text('', 'Can' + \"cel\")", True) == [("", "Cancel", None)]

    used = {("a", "b", None), ("", "c", "d"), ("", "e", None)}
    shared = {"de": {("", "e"): ["E"]}, "pl": {("", "e"): ["E"]}}
    whole = {("a", "b"): ["B"], ("", "c"): ["C", "D"]}
    assert not check_translations({"de": whole}, shared, used)
    assert check_translations({"de": whole, "pl": {("a", "b"): ["B"]}}, shared, used) == [
        "locales/pl/krtek.po: has no translation:  | c | d"]
    assert check_translations({"de": whole | {("a", "b"): [""]}}, shared, used) == [
        "locales/de/krtek.po: has no translation: a | b"]
    assert check_translations({"de": whole}, {"de": {}}, used) == [
        "locales/de/krtek.po: has no translation:  | e"]
    assert check_translations({"de": whole | {("a", "x"): ["X"]}}, shared, used) == [
        "locales/de/krtek.po: is not used: a | x"]

    def shown_as_they_are(source):
        return [text for _, text in untranslated(source)]

    assert shown_as_they_are(
        'title: "Krtek"; text: "Hello"; name: "x"; // text: "No"\nstate: "on"') == ["Hello"]
    assert shown_as_they_are("text: 'Hello'") == ["Hello"]
    assert shown_as_they_are('text: ("Hello")\nstate: "on"') == ["Hello"]
    assert shown_as_they_are('text: on ? "Hello" : Tr.now.text("a", "b" + "cd")') == ["Hello"]
    assert shown_as_they_are('text: on\n    ? "Hello"\n    : "Bye"\nstate: "on"') == ["Hello", "Bye"]
    assert shown_as_they_are('text: { return "Hello" }') == ["Hello"]
    assert not shown_as_they_are('text: state === "on" ? page.text : ""\nstate: "off"')
    assert not shown_as_they_are('text: ("on" === state) ? page.text : ""')
    assert shown_as_they_are('text: "on" != state ? "Hello" : ""') == ["Hello"]
    assert not shown_as_they_are('text: labels["cancel"]')
    assert not shown_as_they_are('text: page.labels()[on ? "cancel" : "close"]')
    assert not shown_as_they_are('text: labels[names["cancel"]]')
    assert shown_as_they_are('text: labels["cancel"] + "Hello"') == ["Hello"]
    assert shown_as_they_are('text: ["Hello", "Bye"][index]') == ["Hello", "Bye"]
    assert shown_as_they_are('text: { return ["Hello"].join() }') == ["Hello"]
    assert shown_as_they_are('text: on ? ["Hello"] : rows[0]') == ["Hello"]


if __name__ == "__main__":
    if sys.argv[1] == "--self-test":
        self_test()
    else:
        directory = Path(sys.argv[1])
        locales = directory / "../packages/mullvad-vpn/locales"
        found = check(directory, read_po((locales / "messages.pot").read_text()),
                      read_new_texts(directory / "tests/new-texts.txt"),
                      {language: read_translations(directory / "locales" / language / "krtek.po")
                       for language in languages(locales)},
                      {language: read_translations(locales / language / "messages.po")
                       for language in languages(locales)})
        print("\n".join(found))
        sys.exit(1 if found else 0)
