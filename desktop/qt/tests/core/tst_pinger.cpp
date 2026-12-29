// SPDX-License-Identifier: GPL-3.0-or-later
// "Ping" of test/unit/private-networks/private-networks.spec.ts, and the running of the program. A
// script stands in for it, so nothing is sent.
#include "tools/ping-command.h"
#include "tools/pinger.h"

#include <QFile>
#include <QTemporaryDir>
#include <QTest>

#include <csignal>

using namespace Qt::StringLiterals;
using namespace krtek::tools;

class PingerTest : public QObject {
    Q_OBJECT

private slots:
    void onlyTakesNumericAddresses() {
        QCOMPARE(pingArguments(u"10.4.200.1"_s),
                 (QStringList{u"-c"_s, u"1"_s, u"-W"_s, u"2"_s, u"10.4.200.1"_s}));
        QCOMPARE(pingArguments(u"FE80:0::1"_s)->last(), u"fe80::1"_s);
        for (const QString &target :
             {u"--help"_s, u"example.com"_s, u"10.0.0.1 -f"_s, u"fe80::1%eth0"_s, QString()})
            QVERIFY2(!pingArguments(target), qPrintable(target));
    }

    void onlyCountsPacketsThatAreKnownToHaveLeft() {
        QCOMPARE(readPingOutput(true, u"64 bytes: icmp_seq=1 ttl=64 time=14.2 ms"_s),
                 (PingProbe{ProbeOutcome::Reply, true, 14.2}));
        QCOMPARE(readPingOutput(true, u"64 bytes: icmp_seq=1 ttl=64 time<1 ms"_s),
                 (PingProbe{ProbeOutcome::Reply, true, 1}));
        QCOMPARE(readPingOutput(false, u"1 packets transmitted, 0 received"_s),
                 (PingProbe{ProbeOutcome::Timeout, true, {}}));
        QCOMPARE(readPingOutput(false, u"From 10.0.0.1 Destination Host Unreachable\n"
                                       "1 packets transmitted, 0 received, +1 errors"_s),
                 (PingProbe{ProbeOutcome::Unreachable, true, {}}));
        QCOMPARE(readPingOutput(false, u"ping: connect: Network is unreachable"_s), PingProbe());
        QCOMPARE(readPingOutput(false, QString()), PingProbe());
    }

    void runsTheProgramWithTheAddressAlone() {
        Pinger pinger(script("echo \"$# $5 $LC_ALL\" > \"$0.seen\"; echo 'time=3.5 ms'"));
        const auto answer = pinger.send(u"10.0.0.1"_s);
        QTRY_VERIFY(answer.isFinished());
        QCOMPARE(answer.result(), (PingProbe{ProbeOutcome::Reply, true, 3.5}));
        QCOMPARE(readFile(u"seen"_s), "5 10.0.0.1 C\n");
    }

    void startsNoProgramForAnythingElse() {
        Pinger pinger(script("touch \"$0.seen\""));
        const auto answer = pinger.send(u"example.com"_s);
        QVERIFY(answer.isFinished());
        QCOMPARE(answer.result(), PingProbe());
        QVERIFY(!QFile::exists(m_folder.filePath(u"ping.seen"_s)));
    }

    void saysWhenThereIsNoProgram() {
        Pinger pinger(m_folder.filePath(u"missing"_s));
        const auto answer = pinger.send(u"10.0.0.1"_s);
        QTRY_VERIFY(answer.isFinished());
        QCOMPARE(answer.result(), PingProbe{.outcome = ProbeOutcome::NotInstalled});
    }

    void saysWhyTheProgramCanNotBeStarted() {
        const QString program = script("exit 0");
        QFile file(program);
        QVERIFY(file.open(QIODevice::WriteOnly) && file.write("#!/nowhere/sh\n") > 0);
        file.close();
        Pinger pinger(program);
        const auto answer = pinger.send(u"10.0.0.1"_s);
        QTRY_VERIFY(answer.isFinished());
        QCOMPARE(answer.result().outcome, ProbeOutcome::NotStarted);
        QVERIFY(!answer.result().reason.isEmpty());
    }

    void killsTheProgramWhenItIsStopped() {
        Pinger pinger(sleepingScript());
        const auto answer = pinger.send(u"10.0.0.1"_s);
        const pid_t process = waitForProcess();
        pinger.stop();
        QVERIFY(answer.isFinished());
        QCOMPARE(answer.result(), PingProbe());
        QVERIFY(!isAlive(process));
    }

    void killsTheProgramWithItsOwner() {
        auto pinger = std::make_unique<Pinger>(sleepingScript());
        const auto answer = pinger->send(u"10.0.0.1"_s);
        const pid_t process = waitForProcess();
        pinger.reset();
        QVERIFY(answer.isFinished());
        QVERIFY(!isAlive(process));
    }

    void doesNotWaitForeverForTheProgram() {
        Pinger pinger(sleepingScript(), std::chrono::milliseconds(300));
        const auto answer = pinger.send(u"10.0.0.1"_s);
        QTRY_VERIFY(answer.isFinished());
        QCOMPARE(answer.result(), PingProbe{.outcome = ProbeOutcome::Timeout});
    }

private:
    QString script(const QByteArray &commands) {
        const QString path = m_folder.filePath(u"ping"_s);
        QFile::remove(path);
        QFile::remove(path + u".seen"_s);
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly))
            qFatal("The script can't be written");
        file.write("#!/bin/sh\n" + commands + "\n");
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    }
    QString sleepingScript() { return script("echo $$ > \"$0.seen\"; exec sleep 600"); }

    QByteArray readFile(const QString &ending) {
        QFile file(m_folder.filePath(u"ping."_s + ending));
        return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
    }
    pid_t waitForProcess() {
        if (!QTest::qWaitFor([this] { return readFile(u"seen"_s).endsWith('\n'); }))
            qFatal("The script doesn't start");
        return readFile(u"seen"_s).trimmed().toInt();
    }
    static bool isAlive(pid_t process) { return ::kill(process, 0) == 0; }

    QTemporaryDir m_folder;
};

QTEST_GUILESS_MAIN(PingerTest)
#include "tst_pinger.moc"
