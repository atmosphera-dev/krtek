// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/log-collector.h"

#include <QDir>
#include <QFile>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::desktop;

class LogCollectorTest : public QObject {
    Q_OBJECT

    QTemporaryDir m_folder;

    // Stands in for krtek-problem-report.
    QString program(const QByteArray &lines) {
        const QString path = m_folder.filePath(u"report"_s);
        QFile file(path);
        if (!file.open(QFile::WriteOnly) || file.write("#!/bin/sh\n" + lines) < 0)
            qFatal("The stand-in can't be written");
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    }

    static std::optional<QString> resultOf(QFuture<std::optional<QString>> future) {
        if (!QTest::qWaitFor([&future] { return future.isFinished(); }, 20'000))
            qFatal("The collecting has no end");
        return future.result();
    }

private slots:
    void hidesTheAccount() {
        QCOMPARE(
            collectArguments(u"/tmp/a.log"_s, u"1234"_s),
            (QStringList{u"collect"_s, u"--output"_s, u"/tmp/a.log"_s, u"--redact"_s, u"1234"_s}));
        QCOMPARE(collectArguments(u"/tmp/a.log"_s, {}),
                 (QStringList{u"collect"_s, u"--output"_s, u"/tmp/a.log"_s}));
    }

    void givesANewFileEachTime() {
        LogCollector collector(program("echo \"$*\" >\"$3\"\n"));
        const auto first = resultOf(collector.collect(u"1234"_s));
        QVERIFY(first);
        QCOMPARE(QFileInfo(*first).path(), QDir::tempPath());
        QFile file(*first);
        QVERIFY(file.open(QFile::ReadOnly));
        QCOMPARE(QString::fromUtf8(file.readAll()).trimmed(),
                 collectArguments(*first, u"1234"_s).join(u' '));
        const auto second = resultOf(collector.collect({}));
        QVERIFY(second && *second != *first);
    }

    void saysWhenItFails() {
        QTest::ignoreMessage(QtWarningMsg, "The logs can't be collected: No space");
        LogCollector failing(program("echo 'No space' >&2; exit 1\n"));
        QVERIFY(!resultOf(failing.collect({})));
        QTest::ignoreMessage(QtWarningMsg, "/nothing/here can't be started");
        LogCollector missing(u"/nothing/here"_s);
        QVERIFY(!resultOf(missing.collect({})));
    }
};

QTEST_GUILESS_MAIN(LogCollectorTest)
#include "tst_log-collector.moc"
