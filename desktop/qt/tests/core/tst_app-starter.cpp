// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/app-starter.h"

#include <QFile>
#include <QTemporaryDir>
#include <QTest>

#include <csignal>
#include <unistd.h>

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;
using krtek::desktop::AppStarter;

class AppStarterTest : public QObject {
    Q_OBJECT

    QTemporaryDir m_folder;

    // Stands in for krtek-exclude.
    QString program(const QByteArray &lines) {
        const QString path = m_folder.filePath(u"exclude"_s);
        QFile file(path);
        if (!file.open(QFile::WriteOnly) || file.write("#!/bin/sh\n" + lines) < 0)
            qFatal("The stand-in can't be written");
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    }

    QByteArray read(const QString &name) const {
        QFile file(m_folder.filePath(name));
        return file.open(QFile::ReadOnly) ? file.readAll() : QByteArray();
    }

    static bool resultOf(QFuture<bool> future) {
        if (!QTest::qWaitFor([&future] { return future.isFinished(); }, 20'000))
            qFatal("The start has no end");
        return future.result();
    }

private slots:
    void init() {
        m_folder = QTemporaryDir();
        QVERIFY(m_folder.isValid());
        qputenv("FOLDER", QFile::encodeName(m_folder.path()));
    }

    // With no shell in between, nothing in an argument has a meaning.
    void handsTheCommandOver() {
        AppStarter starter(program("printf '%s|' \"$@\" >\"$FOLDER/new\"\n"
                                   "mv \"$FOLDER/new\" \"$FOLDER/arguments\"\n"),
                           1h);
        QVERIFY(resultOf(starter.start({u"my app"_s, u"$(touch x); 'y'"_s, {}, u"-z"_s})));
        QCOMPARE(read(u"arguments"_s), "my app|$(touch x); 'y'||-z|");
    }

    void saysWhenItFails() {
        AppStarter failing(program("exit 1\n"), 1h);
        QVERIFY(!resultOf(failing.start({u"app"_s})));
        // Ended, but not because it could not start.
        AppStarter ending(program("exit 3\n"), 1h);
        QVERIFY(resultOf(ending.start({u"app"_s})));
        QTest::ignoreMessage(QtWarningMsg, "/nothing/here can't be started");
        AppStarter missing(u"/nothing/here"_s, 1h);
        QVERIFY(!resultOf(missing.start({u"app"_s})));
    }

    void hasStartedWhenItIsStillThere() {
        AppStarter starter(program("while [ ! -e \"$FOLDER/end\" ]; do sleep 0.05; done\n"
                                   "touch \"$FOLDER/ended\"; exit 1\n"),
                           1ms);
        const auto future = starter.start({u"app"_s});
        QVERIFY(resultOf(future));
        // How it ends later changes nothing.
        QFile end(m_folder.filePath(u"end"_s));
        QVERIFY(end.open(QFile::WriteOnly));
        QTRY_VERIFY(QFile::exists(m_folder.filePath(u"ended"_s)));
        QCOMPARE(future.resultCount(), 1);
    }

    void livesOnWithoutKrtek() {
        std::optional<AppStarter> starter(
            std::in_place,
            program("echo $$ >\"$FOLDER/new\"\n"
                    "mv \"$FOLDER/new\" \"$FOLDER/pid\"\nexec sleep 60\n"),
            1h);
        const auto future = starter->start({u"app"_s});
        QTRY_VERIFY(!read(u"pid"_s).isEmpty());
        starter.reset();
        const pid_t pid = read(u"pid"_s).trimmed().toInt();
        QVERIFY(pid > 0);
        QCOMPARE(::kill(pid, 0), 0);
        // In a session of its own, so the end of a terminal doesn't end it either.
        QCOMPARE(::getsid(pid), pid);
        ::kill(pid, SIGKILL);
    }
};

QTEST_GUILESS_MAIN(AppStarterTest)
#include "tst_app-starter.moc"
