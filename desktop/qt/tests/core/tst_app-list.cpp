// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/app-list.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

class AppListTest : public QObject {
    Q_OBJECT

    QTemporaryDir m_folder;

    QString add(const QString &path, const QByteArray &contents) {
        const QString full = m_folder.filePath(path);
        QDir().mkpath(QFileInfo(full).path());
        QFile file(full);
        if (!file.open(QFile::WriteOnly) || file.write(contents) != contents.size())
            qFatal("%ls can't be written", qUtf16Printable(full));
        return full;
    }

    QString addApp(const QString &name, const QByteArray &lines) {
        return add(u"share/applications/%1.desktop"_s.arg(name),
                   "[Desktop Entry]\nType=Application\n" + lines);
    }

private slots:
    void init() {
        m_folder = QTemporaryDir();
        QVERIFY(m_folder.isValid());
        qputenv("HOME", QFile::encodeName(m_folder.filePath(u"home"_s)));
        qputenv("XDG_DATA_DIRS", QFile::encodeName(m_folder.filePath(u"share"_s)));
        qputenv("XDG_CURRENT_DESKTOP", "niri");
        qputenv("PATH", ""); // no gsettings
    }

    void listsWhatIsInTheMenu() {
        const QString files = addApp(u"files"_s, "Name=Files\nExec=files --new %U\nIcon=files\n");
        const QString browser = addApp(u"browser"_s, "Name=Browser\nName[de]=Netz\n"
                                                     "Exec=/usr/bin/firefox %u\nIcon=none\n");
        addApp(u"krtek"_s, "Name=Krtek\nExec=krtek-gui\n");
        addApp(u"hidden"_s, "Name=Hidden\nExec=hidden\nNoDisplay=true\n");
        addApp(u"other"_s, "Name=Other\nExec=other\nOnlyShowIn=KDE;\n");
        addApp(u"nameless"_s, "Exec=nameless\n");
        const QString icon = add(u"share/icons/hicolor/scalable/apps/files.svg"_s, "<svg/>");

        const App filesApp{.path = files,
                           .name = u"Files"_s,
                           .iconPath = icon,
                           .command = QStringList{u"files"_s, u"--new"_s}};
        App browserApp{.path = browser,
                       .name = u"Browser"_s,
                       .command = QStringList{u"/usr/bin/firefox"_s},
                       .warning = AppWarning::MayRunAlready};
        QCOMPARE(installedApps(u"en"_s), (QList{browserApp, filesApp}));
        browserApp.name = u"Netz"_s;
        QCOMPARE(installedApps(u"de"_s), (QList{filesApp, browserApp}));
    }

    // It can't be started, and says so when the user tries.
    void keepsAnAppWithABrokenCommand() {
        addApp(u"broken"_s, "Name=Broken\nExec=broken \"no end\n");
        const auto apps = installedApps(u"en"_s);
        QCOMPARE(apps.size(), 1);
        QVERIFY(!apps.first().command);
        QCOMPARE(apps.first().warning, AppWarning::None);
    }

    void knowsAppsThatMakeProblems() {
        using enum AppWarning;
        QCOMPARE(warningFor({u"/opt/google/chrome/google-chrome-stable"_s}), MayRunAlready);
        QCOMPARE(warningFor({u"xfce4-terminal"_s, u"--tab"_s}), MayRunAlready);
        QCOMPARE(warningFor({u"/usr/bin/gnome-terminal"_s}), StartsElsewhere);
        QCOMPARE(warningFor({u"env"_s, u"firefox"_s}), None);
        QCOMPARE(warningFor({u"firefox-nightly"_s}), None);
        QCOMPARE(warningFor({}), None);
    }

    void sortsAsPeopleDo() {
        QList<App> apps;
        for (const auto &name : {u"Zoo"_s, u"\u00c4pfel"_s, u"files"_s, u"Archive"_s, u"Files"_s})
            apps << App{.name = name};
        sortByName(apps, QLocale(QLocale::German));
        QStringList names;
        for (const auto &app : std::as_const(apps))
            names << app.name;
        QCOMPARE(names,
                 (QStringList{u"\u00c4pfel"_s, u"Archive"_s, u"files"_s, u"Files"_s, u"Zoo"_s}));
    }

    void startsAChosenFile() {
        QCOMPARE(commandOfFile(u"/opt/My app/run"_s), QStringList{u"/opt/My app/run"_s});
        QCOMPARE(commandOfFile(addApp(u"one"_s, "Name=One\nExec=\"my app\" -x %f\n")),
                 (QStringList{u"my app"_s, u"-x"_s}));
        const QString titled = addApp(u"titled"_s, "Name=Mole\nExec=run --title %c %k\n");
        const QStringList command{u"run"_s, u"--title"_s, u"Mole"_s, titled};
        QCOMPARE(commandOfFile(titled), command);
        QCOMPARE(appFrom(titled, {}, {}, IconFinder({}, {})).value_or(App()).command, command);
        QVERIFY(!commandOfFile(addApp(u"two"_s, "Name=Two\n")));
        QVERIFY(!commandOfFile(addApp(u"three"_s, "Name=Three\nExec='\n")));
        QVERIFY(!commandOfFile(u"/nothing/here.desktop"_s));
    }
};

QTEST_GUILESS_MAIN(AppListTest)
#include "tst_app-list.moc"
