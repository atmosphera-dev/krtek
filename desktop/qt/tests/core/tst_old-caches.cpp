// SPDX-License-Identifier: GPL-3.0-or-later
#include "old-caches.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

void write(const QString &path) {
    QVERIFY(QDir().mkpath(QFileInfo(path).path()));
    QFile file(path);
    QVERIFY(file.open(QFile::WriteOnly));
    file.write("contents");
}

} // namespace

class OldCachesTest : public QObject {
    Q_OBJECT

private slots:
    void removesOnlyTheCaches() {
        const QTemporaryDir folder;
        write(folder.filePath(u"Cache/Cache_Data/index"_s));
        write(folder.filePath(u"Code Cache/js/index"_s));
        write(folder.filePath(u"GPUCache/data_0"_s));
        write(folder.filePath(u"Local Storage/leveldb/LOG"_s));
        write(folder.filePath(u"gui_settings.json"_s));
        write(folder.filePath(u"logs/frontend-main.log"_s));
        write(folder.filePath(u"Of the user/Cache/file"_s));
        QCOMPARE(removeOldCaches(folder.path()),
                 (QStringList{u"Cache"_s, u"Code Cache"_s, u"GPUCache"_s, u"Local Storage"_s}));
        QCOMPARE(QDir(folder.path()).entryList(QDir::AllEntries | QDir::NoDotAndDotDot, QDir::Name),
                 (QStringList{u"Of the user"_s, u"gui_settings.json"_s, u"logs"_s}));
        QVERIFY(QFile::exists(folder.filePath(u"logs/frontend-main.log"_s)));
        QVERIFY(QFile::exists(folder.filePath(u"Of the user/Cache/file"_s)));
        QCOMPARE(removeOldCaches(folder.path()), QStringList());
    }

    void leavesFilesAndLinks() {
        const QTemporaryDir folder;
        const QTemporaryDir elsewhere;
        write(folder.filePath(u"Cache"_s));
        write(elsewhere.filePath(u"file"_s));
        QVERIFY(QFile::link(elsewhere.path(), folder.filePath(u"GPUCache"_s)));
        QVERIFY(QDir(folder.path()).mkdir(u"Code Cache"_s));
        QVERIFY(QFile::link(elsewhere.path(), folder.filePath(u"Code Cache/link"_s)));
        QCOMPARE(removeOldCaches(folder.path()), QStringList{u"Code Cache"_s});
        QVERIFY(QFile::exists(folder.filePath(u"Cache"_s)));
        QVERIFY(QFileInfo(folder.filePath(u"GPUCache"_s)).isSymLink());
        QVERIFY(QFile::exists(elsewhere.filePath(u"file"_s)));
    }

    void needsNoFolder() { QCOMPARE(removeOldCaches(u"/nothing/here"_s), QStringList()); }
};

QTEST_GUILESS_MAIN(OldCachesTest)
#include "tst_old-caches.moc"
