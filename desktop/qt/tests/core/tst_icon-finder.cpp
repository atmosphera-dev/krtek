// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/icon-finder.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

class IconFinderTest : public QObject {
    Q_OBJECT

    QTemporaryDir m_folder;

    QString at(const QString &path) const { return m_folder.filePath(path); }

    void addFile(const QString &path, const QByteArray &contents = {}) {
        QVERIFY(QDir().mkpath(QFileInfo(at(path)).path()));
        QFile file(at(path));
        QVERIFY(file.open(QFile::WriteOnly));
        file.write(contents);
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    }

private slots:
    void init() {
        m_folder = QTemporaryDir();
        QVERIFY(m_folder.isValid());
    }

    void looksWhereTheDesktopSays() {
        QCOMPARE(iconFolders(u"/home/mole"_s, {u"/home/mole/.local/share"_s, u"/usr/share"_s}),
                 (QStringList{u"/home/mole/.icons"_s, u"/home/mole/.local/share/icons"_s,
                              u"/usr/share/icons"_s, u"/usr/share/pixmaps"_s}));
        QCOMPARE(iconFolders({}, {}), QStringList{u"/usr/share/pixmaps"_s});
    }

    // Each step has something better than the one before.
    void takesTheBestOne() {
        const QStringList steps{
            u"second/hicolor/scalable/apps/mole.svg"_s, u"first/Other/scalable/apps/mole.svg"_s,
            u"first/hicolor/16x16/apps/mole.png"_s,     u"first/hicolor/64x64/apps/mole.png"_s,
            u"first/hicolor/128x128/apps/mole.png"_s,   u"first/hicolor/256x256/apps/mole.png"_s,
            u"first/hicolor/scalable/apps/mole.png"_s,  u"first/hicolor/scalable/apps/mole.svg"_s,
            u"first/Chosen/16x16/apps/mole.png"_s,      u"first/mole.png"_s};
        for (const auto &path : steps) {
            addFile(path);
            const IconFinder finder({at(u"none"_s), at(u"first"_s), at(u"second"_s)}, u"Chosen"_s);
            QCOMPARE(finder.find(u"mole"_s), at(path));
        }
    }

    void findsOnlyPicturesWithThisName() {
        addFile(u"icons/hicolor/256x256/apps/mole.xpm"_s);
        addFile(u"icons/hicolor/256x256/apps/moles.png"_s);
        addFile(u"icons/hicolor/symbolic/apps/mole.svg"_s);
        addFile(u"secret.png"_s);
        QVERIFY(QDir().mkpath(at(u"icons/mole.png"_s)));
        const IconFinder finder({at(u"icons"_s)}, {});
        QCOMPARE(finder.find(u"mole"_s), QString());
        QCOMPARE(finder.find({}), QString());
        QCOMPARE(finder.find(u"../secret"_s), QString());
    }

    void takesAPathAsItIs() {
        addFile(u"mole.jpg"_s);
        const IconFinder finder({}, {});
        QCOMPARE(finder.find(at(u"mole.jpg"_s)), at(u"mole.jpg"_s));
        QCOMPARE(finder.find(at(u"gone.jpg"_s)), QString());
    }

    void asksForTheTheme() {
        addFile(u"gsettings"_s, "#!/bin/sh\n[ \"$*\" = 'get org.gnome.desktop.interface icon-theme'"
                                " ] && echo \"'Papirus Dark'\"\n");
        QCOMPARE(chosenIconTheme(at(u"gsettings"_s)), u"Papirus Dark"_s);
        addFile(u"broken"_s, "#!/bin/sh\necho \"'Papirus'\"; exit 1\n");
        QCOMPARE(chosenIconTheme(at(u"broken"_s)), QString());
        QCOMPARE(chosenIconTheme(at(u"gone"_s)), QString());
    }
};

QTEST_GUILESS_MAIN(IconFinderTest)
#include "tst_icon-finder.moc"
