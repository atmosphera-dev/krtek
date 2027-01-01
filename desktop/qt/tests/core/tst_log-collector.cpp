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

    static QByteArray contentsOf(const QString &path) {
        QFile file(path);
        return file.open(QFile::ReadOnly) ? file.readAll() : QByteArray();
    }

    // The folders that are there now.
    static QStringList reports() { return QDir::temp().entryList({u"krtek-??????"_s}, QDir::Dirs); }

private slots:
    // The rules of `redact_custom_strings` in mullvad-problem-report.
    void removesTheNumberAsTheProgramDoes() {
        QCOMPARE(withoutNumber("a 1234 b=1234\n12341234 5\n", u"1234"_s),
                 "a [REDACTED] b=[REDACTED]\n[REDACTED][REDACTED] 5\n");
        // Only exactly this text.
        QCOMPARE(withoutNumber("12 34 1235 \xc3\xa4", u"1234"_s), "12 34 1235 \xc3\xa4");
        QCOMPARE(withoutNumber("a 1234", {}), "a 1234");
    }

    // Everybody on the computer can read arguments.
    void keepsTheNumberToItself() {
        LogCollector collector(program("echo \"$*, account 1234\" >\"$3\"\nchmod 444 \"$3\"\n"));
        const auto path = resultOf(collector.collect(u"1234"_s));
        QVERIFY(path);
        QCOMPARE(contentsOf(*path),
                 "collect --output " + path->toUtf8() + ", account [REDACTED]\n");
    }

    void writesWhereOnlyTheUserCanLook() {
        LogCollector collector(program("stat -c %a \"$(dirname \"$3\")\" >\"$3\"\n"));
        const auto path = resultOf(collector.collect({}));
        QVERIFY(path);
        // Before the first line was written.
        QCOMPARE(contentsOf(*path), "700\n");
        QCOMPARE(QFileInfo(QFileInfo(*path).path()).path(), QDir::tempPath());
    }

    void removesAReportThatIsNotNeeded() {
        std::optional<LogCollector> collector(std::in_place, program("echo Logs >\"$3\"\n"));
        const auto first = resultOf(collector->collect({}));
        QVERIFY(first && QFile::exists(*first));
        const auto second = resultOf(collector->collect({}));
        QVERIFY(second && QFile::exists(*second));
        QVERIFY(!QFileInfo::exists(QFileInfo(*first).path()));
        collector.reset();
        QVERIFY(!QFileInfo::exists(QFileInfo(*second).path()));
    }

    void leavesNothingWhenKrtekEndsMeanwhile() {
        std::optional<LogCollector> collector(std::in_place,
                                              program("echo Logs >\"$3\"\nexec sleep 60\n"));
        const auto future = collector->collect({});
        QTRY_COMPARE(reports().size(), 1);
        const QString folder = QDir::temp().filePath(reports().first());
        QTRY_VERIFY(!QDir(folder).isEmpty());
        QTest::failOnWarning();
        collector.reset();
        QVERIFY(reports().isEmpty());
    }

    void saysWhenItFails() {
        QTest::ignoreMessage(QtWarningMsg, "The logs can't be collected: No space");
        LogCollector failing(program("echo 'No space' >&2; exit 1\n"));
        QVERIFY(!resultOf(failing.collect({})));
        QTest::ignoreMessage(QtWarningMsg, "/nothing/here can't be started");
        LogCollector missing(u"/nothing/here"_s);
        QVERIFY(!resultOf(missing.collect({})));
        QTest::ignoreMessage(QtWarningMsg, "The collected logs can't be prepared");
        LogCollector lazy(program("exit 0\n"));
        QVERIFY(!resultOf(lazy.collect({})));
        QVERIFY(reports().isEmpty());
    }
};

QTEST_GUILESS_MAIN(LogCollectorTest)
#include "tst_log-collector.moc"
