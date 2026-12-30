// SPDX-License-Identifier: GPL-3.0-or-later
// The program itself, from its start to its end. There is no service, so it waits for one.
#include "app-info.h"
#include "bus-peer.h"
#include "preferences-file.h"
#include "single-instance.h"

#include <QDBusConnectionInterface>
#include <QDir>
#include <QProcess>
#include <QSignalSpy>
#include <QThread>

#include <csignal>

using namespace Qt::StringLiterals;
using namespace krtek;
using app::SingleInstance;

namespace {

constexpr int patience = 60'000;

QString logs() {
    return preferencesFolder() + u"/logs"_s;
}

bool isRunning() {
    return QDBusConnection::sessionBus().interface()->isServiceRegistered(
        QString::fromLatin1(appId));
}

struct Program {
    Program() {
        process.setProcessChannelMode(QProcess::ForwardedChannels);
        process.start(QStringLiteral(KRTEK_GUI), QStringList());
    }
    // Finished, and not by a crash.
    int waitForEnd() {
        if (!process.waitForFinished(patience) || process.exitStatus() != QProcess::NormalExit)
            return -1;
        return process.exitCode();
    }
    void end(int signal) const { kill(static_cast<pid_t>(process.processId()), signal); }

    QProcess process;
};

} // namespace

class ProgramTest : public QObject {
    Q_OBJECT

private slots:
    void runsOnlyOnce() {
        Program first;
        QTRY_VERIFY_WITH_TIMEOUT(isRunning(), patience);
        Program second;
        QCOMPARE(second.waitForEnd(), 0);
        // It has not touched anything of the first one.
        QVERIFY(!QFile::exists(logs() + u"/frontend-main.old.log"_s));
        QCOMPARE(first.process.state(), QProcess::Running);
        first.end(SIGINT);
        QCOMPARE(first.waitForEnd(), 0);
        QVERIFY(!isRunning());
    }

    void removesTheCachesOfTheElectronApp() {
        const QDir folder(preferencesFolder());
        QVERIFY(folder.mkpath(u"GPUCache/index"_s));
        Program program;
        QTRY_VERIFY_WITH_TIMEOUT(!folder.exists(u"GPUCache"_s), patience);
        QVERIFY(folder.exists(u"logs"_s));
        QTRY_VERIFY_WITH_TIMEOUT(isRunning(), patience);
        program.end(SIGINT);
        QCOMPARE(program.waitForEnd(), 0);
    }

    // The packages send SIGINT, and the end of a session sends SIGTERM.
    void endsWhenAskedTo_data() {
        QTest::addColumn<int>("signal");
        QTest::newRow("SIGINT") << SIGINT;
        QTest::newRow("SIGTERM") << SIGTERM;
    }

    void endsWhenAskedTo() {
        QFETCH(int, signal);
        Program program;
        QTRY_VERIFY_WITH_TIMEOUT(isRunning(), patience);
        program.end(signal);
        QCOMPARE(program.waitForEnd(), 0);
        QVERIFY(!isRunning());
        QFile file(logs() + u"/frontend-main.log"_s);
        QVERIFY(file.open(QFile::ReadOnly));
        const auto lines = QString::fromUtf8(file.readAll()).trimmed().split(u'\n');
        QVERIFY2(lines.first().endsWith(u"][info] Running version "_s + productVersion()),
                 qPrintable(lines.first()));
        QVERIFY2(lines.last().endsWith(u"][info] The app has ended"), qPrintable(lines.last()));
    }

    void handsItsTokenToTheOneThatRuns() {
        SingleInstance first(QDBusConnection::sessionBus());
        QCOMPARE(first.begin({}), SingleInstance::Role::First);
        QSignalSpy activated(&first, &SingleInstance::activated);
        // It waits for the first one, which lives in this thread.
        auto role = SingleInstance::Role::First;
        const std::unique_ptr<QThread> starter(QThread::create([&role] {
            const BusPeer peer(u"second"_s);
            role = SingleInstance(peer.bus).begin(u"token"_s);
        }));
        starter->start();
        QTRY_VERIFY(starter->isFinished());
        QCOMPARE(role, SingleInstance::Role::Second);
        QCOMPARE(activated, QList<QVariantList>{{u"token"_s}});

        // Other ways in which the desktop can start it.
        const BusPeer desktop(u"desktop"_s);
        const auto name = QString::fromLatin1(appId);
        const auto path = u"/io/github/alexindigo/krtek"_s;
        const auto interface = u"org.freedesktop.Application"_s;
        const QVariantMap platformData{{u"activation-token"_s, u"other"_s}};
        desktop.ask(name, path, interface, u"Open"_s, {QStringList(), platformData});
        desktop.ask(name, path, interface, u"ActivateAction"_s,
                    {u"any"_s, QVariantList(), platformData});
        QCOMPARE(activated.size(), 3);
        QCOMPARE(activated.last(), QVariantList{u"other"_s});
    }

    void saysWhenTheOtherOneDoesNotAnswer() {
        // Somebody has the name, but nothing behind it.
        BusPeer other(u"other"_s);
        QVERIFY(other.bus.registerService(QString::fromLatin1(appId)));
        QCOMPARE(SingleInstance(QDBusConnection::sessionBus()).begin({}),
                 SingleInstance::Role::Unanswered);
    }

    void usesATokenOnlyOnce() {
        qputenv("XDG_ACTIVATION_TOKEN", "token");
        QCOMPARE(app::takeActivationToken(), u"token"_s);
        QCOMPARE(app::takeActivationToken(), QString());
        QVERIFY(!qEnvironmentVariableIsSet("XDG_ACTIVATION_TOKEN"));
    }
};

QTEST_GUILESS_MAIN(ProgramTest)
#include "tst_program.moc"
