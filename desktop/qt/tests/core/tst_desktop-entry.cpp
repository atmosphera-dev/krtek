// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-info.h"
#include "desktop/desktop-entry.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

namespace {

DesktopEntry parse(const QByteArray &lines, const QString &language = {}) {
    const auto entry = parseDesktopEntry("[Desktop Entry]\nType=Application\n" + lines, language);
    if (!entry)
        qFatal("This is not an entry: %s", lines.constData());
    return *entry;
}

} // namespace

class DesktopEntryTest : public QObject {
    Q_OBJECT

private slots:
    void readsWhatIsNeeded() {
        const auto entry = parse("# Name=Comment\nName = Two words \nIcon=icon\nExec=run --it=1\n"
                                 "NotShowIn=KDE;GNOME;\nOnlyShowIn=niri\nTerminal=true\n"
                                 "[Desktop Action new]\nName=Other\nExec=other\nNoDisplay=true\n");
        QCOMPARE(entry.type, u"Application"_s);
        QCOMPARE(entry.name, u"Two words"_s);
        QCOMPARE(entry.icon, u"icon"_s);
        QCOMPARE(entry.exec, u"run --it=1"_s);
        QCOMPARE(entry.notShowIn, (QStringList{u"KDE"_s, u"GNOME"_s}));
        QCOMPARE(entry.onlyShowIn, QStringList{u"niri"_s});
        QVERIFY(entry.isInTerminal);
        QVERIFY(!entry.isHidden);
    }

    // The one that the packages install.
    void readsThatOfKrtek() {
        const auto id = QString::fromLatin1(krtek::appId);
        const auto entry = readDesktopEntry(QStringLiteral(KRTEK_ASSETS "/") + id + u".desktop"_s);
        QVERIFY(entry);
        QCOMPARE(entry->name, krtek::productName());
        QCOMPARE(entry->icon, id);
        QCOMPARE(splitExec(entry->exec.value_or(QString())), QStringList{u"krtek-gui"_s});
        QVERIFY(isInMenu(*entry, {}));
    }

    // The Electron app lost it if nothing came after it.
    void readsTheLastLine() {
        QCOMPARE(parse("Name=App\nExec=last").exec, u"last"_s);
        QCOMPARE(parse("Exec=run\r\nName=App\r\n").name, u"App"_s);
    }

    void needsANameAndAType() {
        QVERIFY(!parseDesktopEntry("[Desktop Entry]\nName=App\n", {}));
        QVERIFY(!parseDesktopEntry("[Desktop Entry]\nType=Application\n", {}));
        QVERIFY(!parseDesktopEntry("Name=App\nType=Application\n", {}));
        QVERIFY(!parseDesktopEntry("[Other]\nName=App\nType=Application\n", {}));
        QVERIFY(!parseDesktopEntry({}, {}));
        QVERIFY(!readDesktopEntry(u"/nothing/here.desktop"_s));
    }

    void usesTheNameInTheLanguage() {
        const QByteArray lines = "Name[de]=Karten\nName=Maps\nName[de_AT]=Koarten\nName=Again\n";
        QCOMPARE(parse(lines).name, u"Maps"_s);
        QCOMPARE(parse(lines, u"de"_s).name, u"Karten"_s);
        QCOMPARE(parse(lines, u"fr"_s).name, u"Maps"_s);
    }

    void isInTheMenuOfSomeDesktops() {
        const QStringList niri{u"niri"_s};
        QVERIFY(isInMenu(parse("Name=App\nExec=run"), niri));
        QVERIFY(isInMenu(parse("Name=App\nExec=run"), {}));
        QVERIFY(!isInMenu(parse("Name=App"), niri));
        for (const QByteArray line : {"NoDisplay=true", "Hidden=true", "Terminal=true", "Type=Link",
                                      "NotShowIn=niri;", "OnlyShowIn=KDE;GNOME;"}) {
            // Of two lines with the same key the first one counts.
            const auto entry = parseDesktopEntry("[Desktop Entry]\n" + line +
                                                     "\nName=App\nExec=run\n"
                                                     "Type=Application\n",
                                                 {});
            QVERIFY2(entry && !isInMenu(*entry, niri), line.constData());
        }
        QVERIFY(isInMenu(parse("Name=App\nExec=run\nOnlyShowIn=KDE;niri;\nNotShowIn=GNOME"), niri));
        QVERIFY(!isInMenu(parse("Name=App\nExec=run\nOnlyShowIn=KDE;"), {}));
    }

    void findsFilesInFolders() {
        const QTemporaryDir folder;
        const auto create = [&folder](const QString &path) {
            const QString full = folder.filePath(path);
            QVERIFY(QDir().mkpath(QFileInfo(full).path()));
            QFile file(full);
            QVERIFY(file.open(QFile::WriteOnly));
        };
        create(u"user/applications/b.desktop"_s);
        create(u"system/applications/a.desktop"_s);
        create(u"system/applications/b.desktop"_s);
        create(u"system/applications/kde/c.desktop"_s);
        create(u"system/applications/readme.txt"_s);
        QVERIFY(QFile::link(folder.filePath(u"system/applications"_s),
                            folder.filePath(u"system/applications/kde/loop"_s)));
        auto found = findDesktopFiles(
            {folder.filePath(u"user"_s), folder.filePath(u"none"_s), folder.filePath(u"system"_s)});
        found.replaceInStrings(folder.path() + u'/', QString());
        QCOMPARE(found,
                 (QStringList{u"user/applications/b.desktop"_s, u"system/applications/a.desktop"_s,
                              u"system/applications/kde/c.desktop"_s}));
    }

    void looksWhereTheDesktopSays() {
        qputenv("HOME", "/home/somebody");
        qunsetenv("XDG_DATA_HOME");
        qputenv("XDG_DATA_DIRS", "/one:/two/");
        QCOMPARE(dataFolders(),
                 (QStringList{u"/home/somebody/.local/share"_s, u"/one"_s, u"/two/"_s}));
        qputenv("XDG_DATA_HOME", "/data/apps");
        QCOMPARE(dataFolders(), (QStringList{u"/data/apps"_s, u"/one"_s, u"/two/"_s}));
        // The rules of the desktop take no other paths than whole ones.
        qputenv("XDG_DATA_HOME", "apps");
        QCOMPARE(dataFolders().first(), u"/home/somebody/.local/share"_s);
        qputenv("XDG_DATA_DIRS", "");
        QCOMPARE(dataFolders().sliced(1), (QStringList{u"/usr/local/share"_s, u"/usr/share"_s}));
        qputenv("XDG_CURRENT_DESKTOP", "ubuntu:GNOME");
        QCOMPARE(currentDesktops(), (QStringList{u"ubuntu"_s, u"GNOME"_s}));
    }

    void splitsACommand_data() {
        QTest::addColumn<QString>("exec");
        QTest::addColumn<QStringList>("command");
        QTest::newRow("simple") << u"run"_s << QStringList{u"run"_s};
        QTest::newRow("spaces") << u"  run  a\tb "_s << QStringList{u"run"_s, u"a"_s, u"b"_s};
        QTest::newRow("quotes") << u"\"/my apps/run\" 'a \"b\"' c\"d e\"f \"\""_s
                                << QStringList{u"/my apps/run"_s, u"a \"b\""_s, u"cd ef"_s, u""_s};
        QTest::newRow("backslashes") << u"run a\\ b \"c\\\"d\\$\\n\\\\\" '\\'"_s
                                     << QStringList{u"run"_s, u"a b"_s, u"c\"d$\\n\\"_s, u"\\"_s};
        QTest::newRow("placeholders") << u"run %U --file=%f -i %i %% 100%% a%"_s
                                      << QStringList{u"run"_s, u"-i"_s, u"%"_s, u"100%"_s, u"a%"_s};
        // It never reaches a shell, so nothing of this means anything.
        QTest::newRow("shell") << u"run $(id) `id` $HOME ; rm > x | y && z"_s
                               << QStringList{u"run"_s, u"$(id)"_s, u"`id`"_s, u"$HOME"_s,
                                              u";"_s,   u"rm"_s,    u">"_s,    u"x"_s,
                                              u"|"_s,   u"y"_s,     u"&&"_s,   u"z"_s};
    }

    void splitsACommand() {
        QFETCH(QString, exec);
        QTEST(splitExec(exec).value_or(QStringList()), "command");
    }

    void fillsInWhatIsKnownAboutTheApp() {
        const EntryValues entry{
            .name = u"My %U app"_s, .icon = u"mole"_s, .path = u"/apps/my app.desktop"_s};
        QCOMPARE(splitExec(u"run --title %c --from=%k %i -x %f"_s, entry),
                 (QStringList{u"run"_s, u"--title"_s, u"My %U app"_s,
                              u"--from=/apps/my app.desktop"_s, u"--icon"_s, u"mole"_s, u"-x"_s}));
        // Without an icon there is no option either. It is never a part of another argument.
        QCOMPARE(splitExec(u"run %i --icon=%i"_s, {.name = u"App"_s}), QStringList{u"run"_s});
    }

    void refusesWhatIsNoCommand() {
        for (const auto &exec : {u""_s, u"  "_s, u"%U"_s, u"\"\" a"_s, u"run \"a"_s, u"run 'a"_s})
            QVERIFY2(!splitExec(exec), qPrintable(exec));
    }

    // The rules for all values come before those for commands.
    void understandsEscapes() {
        const auto entry =
            parse("Name=A\\sB\\\\C\nExec=wine C:\\\\\\\\games\\\\\\\\it.exe \"a \\\\\"b\\\\\"\"\n");
        QCOMPARE(entry.name, u"A B\\C"_s);
        QCOMPARE(splitExec(*entry.exec),
                 (QStringList{u"wine"_s, u"C:\\games\\it.exe"_s, u"a \"b\""_s}));
    }
};

QTEST_APPLESS_MAIN(DesktopEntryTest)
#include "tst_desktop-entry.moc"
