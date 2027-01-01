#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""The translations in locales/ fit their English texts.

Checks what a program can see: placeholders, tags, names, plural forms, quotation marks, and texts
that are empty or still English. same-as-english.txt has those that may be, with a tab between the
languages ("*" for all) and the text.
"""
import re
import sys
from collections import Counter
from pathlib import Path

import po

PLACEHOLDER = re.compile(r"%\(\w+\)[sd]|%[sd%]|</?\w+>|\\n")
NAMES = ("Krtek", "Mullvad", "WireGuard", "AmneziaWG", "Amnezia", "GitHub", "Split DNS", "DNS", "MTU",
         "TCP", "UDP", "Datapacket", "CDN77", "Quad9", "Cloudflare", "AllowedIPs", "Chrome", "ping")
# As the shared catalog has them.
QUOTES = {
    **dict.fromkeys(("de",), "„“"),
    **dict.fromkeys(("pl",), "„”"),
    **dict.fromkeys(("es", "fa", "nb", "ru", "uk"), "«»"),
    **dict.fromkeys(("fr",), ("«\u00a0", "\u00a0»")),
    **dict.fromkeys(("ja", "zh-TW"), "「」"),
    **dict.fromkeys(("zh-CN",), "“”"),
}
STRAIGHT = '""'
ANY_QUOTE = re.compile("[\"“”„«»「」]")


def quote_problem(text, english, language):
    opening, closing = QUOTES.get(language, STRAIGHT)
    rest, count = re.subn(re.escape(opening) + "(.*?)" + re.escape(closing), r"\1", text)
    if ANY_QUOTE.search(rest):
        return "has other quotation marks"
    if count < len(ANY_QUOTE.findall(english)) // 2:
        return "has no quotation marks"
    return None


def names_missing(text, english):
    def words(source):
        return {name for name in NAMES if re.search(rf"(?<![A-Za-z]){re.escape(name)}(?![a-z])", source)}
    # "Ping" is a word that many languages write in their own way, "ping" the program.
    return sorted(words(english) - {name for name in NAMES if name in text} - {"ping"})


def problems_of(text, english, language, may_be_english):
    if not text.strip():
        yield "is empty"
        return
    if Counter(PLACEHOLDER.findall(text)) != Counter(PLACEHOLDER.findall(english)):
        yield "has other placeholders or tags"
    if missing := names_missing(text, english):
        yield "misses " + ", ".join(missing)
    if problem := quote_problem(text, english, language):
        yield problem
    if text != text.strip() or "  " in text:
        yield "has spaces too many"
    if text == english and not may_be_english:
        yield "is English"


def check_file(source, shared_rule, language, same):
    problems = []
    for entry in po.entries(source):
        english, forms = entry["msgid"], po.forms(entry)
        if not english:
            if po.header_field(forms[0], "Plural-Forms") != shared_rule:
                problems.append("another rule for plurals than in the shared catalog")
            continue
        plural = entry.get("msgid_plural")
        wanted = po.form_count(shared_rule) if plural is not None else 1
        if len(forms) != wanted:
            problems.append(f"{len(forms)} forms instead of {wanted}: {english}")
        for text in forms:
            may_be_english = english in same.get("*", ()) or english in same.get(language, ())
            problems += [f"{problem}: {english} -> {text}"
                         for problem in problems_of(text, plural or english, language, may_be_english)]
    return problems


def read_same(source):
    same = {}
    for line in source.splitlines():
        if line and not line.startswith("#"):
            languages, text = line.split("\t")
            for language in languages.split():
                same.setdefault(language, set()).add(text)
    return same


def self_test():
    def problems(text, english, language="de", same=False):
        return list(problems_of(text, english, language, same))

    assert not problems("Noch %(count)d", "%(count)d more")
    assert problems("Noch %(zahl)d", "%(count)d more") == ["has other placeholders or tags"]
    assert problems("Noch", "<b>More</b>") == ["has other placeholders or tags"]
    assert problems("5% weg", "%(loss)d%% loss") == ["has other placeholders or tags"]
    assert problems(" ", "More") == ["is empty"]
    assert problems("More", "More") == ["is English"]
    assert not problems("Ethernet", "Ethernet", same=True)
    assert problems("Tunnel aus", "WireGuard is off") == ["misses WireGuard"]
    assert not problems("%(names)s ist da", "%(names)s is there")
    assert not problems("„Ping“ fehlt", "“Ping” is missing")
    assert problems('"Ping" fehlt', "“Ping” is missing") == ["has other quotation marks"]
    assert problems("Ping fehlt", "“Ping” is missing") == ["has no quotation marks"]
    assert not problems("«\u00a0Ping\u00a0» manque", '"Ping" is missing', "fr")
    assert problems("« Ping » manque", '"Ping" is missing', "fr") == ["has other quotation marks"]
    assert problems("Zwei  Wege ", "Two ways") == ["has spaces too many"]

    rule = "nplurals=2; plural=(n != 1);"
    header = f'msgid ""\nmsgstr "Plural-Forms: {rule}\\n"\n\n'
    entry = 'msgid "%d day"\nmsgid_plural "%d days"\nmsgstr[0] "%d Tag"\n'
    assert check_file(header + entry, rule, "de", {}) == ["1 forms instead of 2: %d day"]
    assert not check_file(header + entry + 'msgstr[1] "%d Tage"\n', rule, "de", {})
    assert check_file(header, "nplurals=1; plural=0;", "de", {}) == [
        "another rule for plurals than in the shared catalog"]
    same = read_same("# note\n*\tVPN\nde nl\tPing\n")
    assert same == {"*": {"VPN"}, "de": {"Ping"}, "nl": {"Ping"}}


if __name__ == "__main__":
    if sys.argv[1] == "--self-test":
        self_test()
    else:
        directory = Path(sys.argv[1])
        shared = directory / "../packages/mullvad-vpn/locales"
        same_as_english = read_same((directory / "tests/same-as-english.txt").read_text())
        found = []
        for name in po.languages(shared):
            header = next(po.entries((shared / name / "messages.po").read_text()))
            found += [f"locales/{name}/krtek.po: {problem}" for problem in check_file(
                (directory / "locales" / name / "krtek.po").read_text(),
                po.header_field(po.forms(header)[0], "Plural-Forms"), name, same_as_english)]
        print("\n".join(found))
        sys.exit(1 if found else 0)
