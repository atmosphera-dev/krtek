#!/usr/bin/env python3
"""What the Qt app starts, reads or tells the user to run, by its sources. For run.sh.

named-by-app.py <desktop/qt>
    Prints one name per line: "file /opt/...", "socket /var/run/...", "unit krtek-....service",
    "krtek <program of the package>" and "system <program of the system>".
named-by-app.py --self-test
"""

import re
import sys
from pathlib import Path

PROGRAM = ("core", "service", "ui", "app")
STRING = r'"(?:\\.|[^"\\\n])*"'
QML_STRING = STRING + r"|'(?:\\.|[^'\\\n])*'"
COMMENT = r"//[^\n]*|/\*.*?\*/"
# Texts that follow each other are one, also with what C++ and Qt put around them.
JOINED = re.compile(rf"(?:{STRING})(?:\s*(?:{STRING}))*")
LITERAL = rf'(?:QStringLiteral\(\s*|QLatin1StringView\(\s*|u)?"([^"\n]*)"'

# A variable for a program, with its value: `QString pingProgram = QStringLiteral("ping")`.
VALUE = re.compile(rf"\b\w*[pP]rogram\s*(?:=|\{{)\s*{LITERAL}")
# A command as a list, with the program first. The variable is called like it, or a command.
LIST = re.compile(rf"\bQStringList\s+(\w+)\s*(?:=\s*)?\{{\s*{LITERAL}")
# Where a program starts, and what it is called there.
START = re.compile(r"(?:(?:\.|->)start|startDetached|execute|setProgram)\(\s*([^,)]+)")
SHELL = re.compile(r"(?:sudo\s+)?(?:systemctl|journalctl)\s|sudo\s")


def without_comments(source, string):
    def blank(match):
        return match.group() if match.group()[0] in "\"'" else " "
    return re.sub(f"{string}|{COMMENT}", blank, source, flags=re.DOTALL)


def texts(code, is_qml):
    if is_qml:
        return [match.group()[1:-1] for match in re.finditer(QML_STRING, code)]
    return ["".join(part[1:-1] for part in re.findall(STRING, match.group()))
            for match in JOINED.finditer(code)]


def programs_of(code):
    """Programs that the app starts itself. A name that can't be found out is an error."""
    found = {match.group(1) for match in VALUE.finditer(code)}
    found |= {program for variable, program in LIST.findall(code)
              if variable == program or variable.lower().endswith("command")}
    if "QProcess" in code:
        for match in START.finditer(code):
            argument = match.group(1).strip()
            if text := re.match(LITERAL, argument):
                found.add(text.group(1))
            elif not re.search("program|command", argument, re.IGNORECASE):
                raise ValueError(f"which program is this? {match.group()}")
    return found


def kind_of(name):
    if name.startswith(("/var/", "/run/")):
        return "socket"
    if name.startswith("/"):
        return "file"
    if name.endswith(".service"):
        return "unit"
    return "krtek" if name == "krtek" or name.startswith("krtek-") else "system"


def names(source, is_qml=False):
    code = without_comments(source, QML_STRING if is_qml else STRING)
    found = programs_of(code)
    for text in texts(code, is_qml):
        for line in text.split(r"\n"):
            words = line.split()
            # Commands for the user. After `sudo` comes another program.
            if SHELL.match(line):
                found |= {words[0], words[1]} if words[0] == "sudo" else {words[0]}
            # Whatever has Krtek's name, wherever it is written.
            found |= {word for word in words
                      if re.fullmatch(r"/(?:opt|usr|etc|var|run|lib|bin)/\S*[kK]rtek\S*", word)
                      or re.fullmatch(r"krtek-[a-z-]*[a-z](?:\.service)?", word)}
    return {(kind_of(name), name) for name in found if name}


def names_in(root):
    found = set()
    for folder in PROGRAM:
        for path in sorted((root / folder).rglob("*")):
            if path.suffix in (".cpp", ".h", ".qml"):
                try:
                    found |= names(path.read_text(encoding="utf-8"), path.suffix == ".qml")
                except ValueError as error:
                    sys.exit(f"{path}: {error}")
    return found


def self_test():
    cases = [
        ('QString pingProgram = QStringLiteral("ping");', {("system", "ping")}),
        ('AppStarter(const QString &program = QStringLiteral("krtek-exclude"),', {("krtek", "krtek-exclude")}),
        ('const QStringList fonts{u"Open Sans"_s}; const QStringList systemctl{\n QStringLiteral("systemctl"), QStringLiteral("krtek-daemon.service")};',
         {("system", "systemctl"), ("unit", "krtek-daemon.service")}),
        ('QStringLiteral("sudo systemctl disable --now krtek-daemon\\n"\n "sudo /opt/Krtek/a/krtek-setup reset")',
         {("system", "sudo"), ("system", "systemctl"), ("krtek", "krtek-daemon"),
          ("file", "/opt/Krtek/a/krtek-setup")}),
        ('QString socket = u"/var/run/krtek"_s;', {("socket", "/var/run/krtek")}),
        ('QProcess::startDetached(u"xdg-open"_s, {})', {("system", "xdg-open")}),
        ('QProcess p; p.start(m_program, {}); p.start(m_command.first()); timer.start();', set()),
        ('// "sudo rm"\n/* u"/opt/Krtek/x" */ log("krtek.tray"); u"krtek-XXXXXX"_s; ":/krtek/x"', set()),
    ]
    for source, expected in cases:
        assert names(source) == expected, (source, names(source))
    assert names("text: 'journalctl --unit krtek-daemon' // \"sudo a\"", True) == {
        ("system", "journalctl"), ("krtek", "krtek-daemon")}
    try:
        names("QProcess p; p.start(what(), {});")
    except ValueError:
        return
    raise AssertionError("a program without a name has to be an error")


if __name__ == "__main__":
    if sys.argv[1] == "--self-test":
        self_test()
    else:
        result = names_in(Path(sys.argv[1]))
        if not result:
            sys.exit(f"The app names nothing in {sys.argv[1]}")
        print("\n".join(" ".join(each) for each in sorted(result)))
