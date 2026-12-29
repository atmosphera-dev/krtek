// SPDX-License-Identifier: GPL-3.0-or-later
#include "log-file.h"

#include <QDir>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;

// The cases about files are the ones of test/unit/logging.spec.ts.
class LogFileTest : public QObject {
    Q_OBJECT

private slots:
    void init() {
        m_folder.emplace();
        write(u"a.log"_s, "a");
        write(u"b.log"_s, "b");
        write(u"b.old.log"_s, "old b");
    }

    void backsUpALog() {
        backUpLog(path(u"a.log"_s));
        QVERIFY(!QFile::exists(path(u"a.log"_s)));
        QCOMPARE(read(u"a.old.log"_s), "a");
    }

    void replacesTheBackup() {
        backUpLog(path(u"b.log"_s));
        QVERIFY(!QFile::exists(path(u"b.log"_s)));
        QCOMPARE(read(u"b.old.log"_s), "b");
        // Without a new log the backup stays.
        backUpLog(path(u"b.log"_s));
        QCOMPARE(read(u"b.old.log"_s), "b");
    }

    void takesOldLogsAway() {
        rotateOrDelete(path(u"b.log"_s));
        QVERIFY(!QFile::exists(path(u"b.log"_s)));
        QCOMPARE(read(u"b.old.log"_s), "b");
        rotateOrDelete(path(u"b.log"_s));
        QVERIFY(!QFile::exists(path(u"b.old.log"_s)));
    }

    void startsANewLogEachTime() {
        const QString folder = path(u"new/logs"_s);
        for (const QString &text : {u"first"_s, u"second"_s, u"third"_s}) {
            LogFile log(folder);
            QVERIFY(log.isOpen());
            QCOMPARE(log.problem(), QString());
            log.write(text);
            log.write(u"end \u00e9"_s);
        }
        QCOMPARE(read(u"new/logs/frontend-main.log"_s), "third\nend \xc3\xa9\n");
        QCOMPARE(read(u"new/logs/frontend-main.old.log"_s), "second\nend \xc3\xa9\n");
    }

    void letsTheLogsOfOtherVersionsGo() {
        QVERIFY(QDir().mkpath(path(u"logs"_s)));
        const QStringList names{u"main"_s, u"renderer"_s, u"frontend"_s, u"frontend-renderer"_s};
        for (const auto &name : names)
            write(u"logs/"_s + name + u".log"_s, "x");
        LogFile(path(u"logs"_s));
        for (const auto &name : names)
            QCOMPARE(read(u"logs/"_s + name + u".old.log"_s), "x");
        LogFile(path(u"logs"_s));
        QCOMPARE(QDir(path(u"logs"_s)).entryList(QDir::Files),
                 (QStringList{u"frontend-main.log"_s, u"frontend-main.old.log"_s}));
    }

    void doesWithoutAPlaceForIt() {
        LogFile log(path(u"a.log/logs"_s));
        QVERIFY(!log.isOpen());
        QVERIFY(!log.problem().isEmpty());
        log.write(u"nothing"_s);
    }

    void writesLinesAsTheElectronApp() {
        const QDateTime time(QDate(2026, 12, 8), QTime(9, 5, 3, 7));
        QCOMPARE(logLine(QtInfoMsg, time, u"text"_s), u"[2026-12-08 09:05:03.007][info] text"_s);
        const auto start = [&time](QtMsgType type) { return logLine(type, time, {}).sliced(25); };
        QCOMPARE(start(QtDebugMsg), u"[debug] "_s);
        QCOMPARE(start(QtWarningMsg), u"[warning] "_s);
        QCOMPARE(start(QtCriticalMsg), u"[error] "_s);
        QCOMPARE(start(QtFatalMsg), u"[error] "_s);
    }

    void takesWhatIsForUsers() {
        QVERIFY(belongsInLogFile(QtInfoMsg, u"krtek.service"_s));
        QVERIFY(belongsInLogFile(QtWarningMsg, u"qt.qpa.wayland"_s));
        QVERIFY(belongsInLogFile(QtCriticalMsg, u"default"_s));
        QVERIFY(!belongsInLogFile(QtDebugMsg, u"krtek.service"_s));
        // These have the keys that the user presses.
        QVERIFY(!belongsInLogFile(QtInfoMsg, u"qt.qpa.input"_s));
        QVERIFY(!belongsInLogFile(QtDebugMsg, u"qt.qpa.input"_s));
    }

    void leavesSecretsOut() {
        const auto number = u"[REDACTED ACCOUNT NUMBER]"_s;
        for (const auto &text :
             {u"1234567890123456"_s, u"1234 5678 9012 3456"_s, u"1234-5678-9012-3456"_s})
            QCOMPARE(withoutSecrets(u"No "_s + text + u"."_s), u"No "_s + number + u"."_s);
        const auto key = QString::fromLatin1(QByteArray(32, 'k').toBase64());
        QCOMPARE(withoutSecrets(u"a="_s + key + u" b="_s + key),
                 u"a=[REDACTED KEY] b=[REDACTED KEY]"_s);
        const auto harmless =
            u"Port 51820, 2026-12-28 10:00:00.000, 12345678901234567 and sha256"_s;
        QCOMPARE(withoutSecrets(harmless), harmless);
    }

private:
    QString path(const QString &name) const { return m_folder->filePath(name); }
    void write(const QString &name, const QByteArray &text) const {
        QFile file(path(name));
        QVERIFY(file.open(QFile::WriteOnly));
        file.write(text);
    }
    QByteArray read(const QString &name) const {
        QFile file(path(name));
        return file.open(QFile::ReadOnly) ? file.readAll() : "missing";
    }

    std::optional<QTemporaryDir> m_folder;
};

QTEST_APPLESS_MAIN(LogFileTest)
#include "tst_log-file.moc"
