// SPDX-License-Identifier: GPL-3.0-or-later
// Ping and DNS check against the fake service. A script stands in for `ping`, so nothing is sent.
#include "dns-check-controller.h"
#include "ping-controller.h"
#include "session-for-tests.h"

#include <QFile>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;

class ToolControllersTest : public QObject {
    Q_OBJECT

private slots:
    void pingsAnAddress() {
        SessionForTests app(u"rules"_s, script("echo 'time=3.5 ms'"));
        app::PingController page(app.session);
        QCOMPARE(page.state().routeNote, u"No probe yet"_s);
        page.edit(u"192.168.1.20"_s);
        page.start();
        QVERIFY(page.state().isRunning);
        QTRY_VERIFY(!page.state().isRunning);
        QCOMPARE(page.state().counts, u"4 sent / 4 received / 0% loss"_s);
        QCOMPARE(page.probes()->rowCount(), 4);
        QCOMPARE(page.routes()->rowCount(), 1);
        QCOMPARE(started(), 4);
    }

    void looksUpANameFirst() {
        SessionForTests app(u"logged-in"_s, script("echo 'time=3.5 ms'"));
        app::PingController page(app.session);
        page.edit(u"nas.example.net"_s);
        page.start();
        QTRY_VERIFY(!page.state().isRunning);
        QCOMPARE(page.state().destination, u"192.0.2.10"_s);
        QCOMPARE(started(), 4);
    }

    void sendsNothingToABlockedAddress() {
        SessionForTests app(u"locked-down"_s, script("echo 'time=3.5 ms'"));
        app::PingController page(app.session);
        page.edit(u"192.0.2.10"_s);
        page.start();
        QTRY_VERIFY(!page.state().isRunning);
        QCOMPARE(page.state().counts, u"0 sent"_s);
        // Also when it is blocked at the last moment.
        const auto probe = waitFor(app.session.networkCalls.ping(u"192.0.2.10"_s));
        QCOMPARE(probe, tools::PingProbe());
        QCOMPARE(started(), 0);
    }

    void sendsNothingOnTheWordOfAFormerService() {
        SessionForTests app(u"logged-in"_s, script("echo 'time=3.5 ms'"));
        app.service.holdNext(u"InspectPingRoute"_s);
        const auto probe = app.session.networkCalls.ping(u"192.0.2.10"_s);
        waitForCall(app.service, u"InspectPingRoute"_s);
        app.service.kill();
        QCOMPARE(waitFor(probe), tools::PingProbe());
        QCOMPARE(started(), 0);
    }

    void stopsWithItsButtonAndWithItsPage() {
        SessionForTests app(u"logged-in"_s, script("exec sleep 600"));
        auto page = std::make_unique<app::PingController>(app.session);
        for (const int number : {1, 2}) {
            page->edit(u"192.0.2.%1"_s.arg(number));
            page->start();
            QTRY_COMPARE(started(), number);
            if (number == 1)
                page->stop();
            else
                page.reset();
            // Not only when its time is over.
            QCOMPARE(running(), 0);
        }
    }

    void doesNotStartAfterItWasStopped() {
        SessionForTests app(u"logged-in"_s, script("exec sleep 600"));
        app.service.holdNext(u"InspectPingRoute"_s);
        const auto probe = app.session.networkCalls.ping(u"192.0.2.10"_s);
        waitForCall(app.service, u"InspectPingRoute"_s);
        app.session.networkCalls.stopPing();
        app.service.release(u"InspectPingRoute"_s);
        QCOMPARE(waitFor(probe), tools::PingProbe());
        QCOMPARE(started(), 0);
    }

    void checksAName() {
        SessionForTests app(u"split-dns"_s);
        app::DnsCheckController page(app.session);
        page.edit(u"a b"_s);
        page.start();
        QVERIFY(page.state().isInvalid);
        page.edit(u"nas.home.arpa"_s);
        page.start();
        QTRY_VERIFY(page.state().hasAnswers);
        QCOMPARE(page.answers()->rowCount(), 2);
        QCOMPARE(page.routes()->rowCount(), 1);
        QCOMPARE(page.state().latency, u"12 ms"_s);
        app.service.failNext(u"RunDnsCheck"_s, u"UNAVAILABLE"_s);
        page.start();
        QTRY_COMPARE(page.state().errorText, u"DNS check unavailable."_s);
    }

    void showsToolsThatAnOldServiceDoesNotHave() {
        SessionForTests app(u"old-service"_s, script("echo 'time=3.5 ms'"));
        app::PingController ping(app.session);
        app::DnsCheckController check(app.session);
        QVERIFY(!ping.state().isAvailable && !check.state().isAvailable);
        ping.edit(u"192.0.2.10"_s);
        ping.start();
        QVERIFY(!ping.state().isRunning);
        QCOMPARE(started(), 0);
    }

private:
    // Notes the number of its process for each start.
    QString script(const QByteArray &commands) {
        const QString path = m_folder.filePath(u"ping"_s);
        QFile::remove(path);
        QFile::remove(path + u".started"_s);
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly))
            qFatal("The script can't be written");
        file.write("#!/bin/sh\necho $$ >> \"$0.started\"\n" + commands + "\n");
        file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    }
    QList<QByteArray> processes() {
        QFile file(m_folder.filePath(u"ping.started"_s));
        if (!file.open(QIODevice::ReadOnly))
            return {};
        QList<QByteArray> lines = file.readAll().split('\n');
        lines.removeLast(); // what comes behind the last line break
        return lines;
    }
    int started() { return int(processes().size()); }
    int running() {
        int count = 0;
        for (const QByteArray &process : processes())
            count += QFile::exists(u"/proc/%1"_s.arg(QString::fromLatin1(process))) ? 1 : 0;
        return count;
    }

    QTemporaryDir m_folder;
};

QTEST_MAIN(ToolControllersTest)
#include "tst_tool-controllers.moc"
