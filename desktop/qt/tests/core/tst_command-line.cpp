// SPDX-License-Identifier: GPL-3.0-or-later
#include "command-line.h"

#include <QTest>

using namespace Qt::StringLiterals;

class CommandLineTest : public QObject {
    Q_OBJECT

private slots:
    void readsOptions_data() {
        QTest::addColumn<QStringList>("arguments");
        QTest::addColumn<bool>("help");
        QTest::addColumn<bool>("version");
        QTest::addColumn<bool>("quitAfterLoad");
        QTest::newRow("none") << QStringList{} << false << false << false;
        QTest::newRow("help") << QStringList{u"--help"_s} << true << false << false;
        QTest::newRow("short help") << QStringList{u"-h"_s} << true << false << false;
        QTest::newRow("version") << QStringList{u"--version"_s} << false << true << false;
        QTest::newRow("test") << QStringList{u"--quit-after-load"_s} << false << false << true;
        QTest::newRow("behind others")
            << QStringList{u"--no-sandbox"_s, u"--version"_s} << false << true << false;
        QTest::newRow("unknown") << QStringList{u"--no-sandbox"_s, u"--disable-gpu"_s, u"file"_s}
                                 << false << false << false;
    }

    void readsOptions() {
        QFETCH(QStringList, arguments);
        const auto commandLine = krtek::parseCommandLine(arguments);
        QTEST(commandLine.help, "help");
        QTEST(commandLine.version, "version");
        QTEST(commandLine.quitAfterLoad, "quitAfterLoad");
    }

    void trustsAnySocketOnlyWhenAsked() {
        QVERIFY(!krtek::parseCommandLine({}).ignoreSocketUidCheck);
        QVERIFY(krtek::parseCommandLine({u"--show-changes"_s, u"--ignore-socket-uid-check"_s})
                    .ignoreSocketUidCheck);
    }

    void helpIsThatOfTheOldApp() {
        QCOMPARE(krtek::helpText(), u"Krtek\n"
                                    "Graphical interface for managing the Krtek daemon\n"
                                    "\n"
                                    "OPTIONS:\n"
                                    "    --help, -h          Print this help text\n"
                                    "    --version           Print the app version"_s);
    }
};

QTEST_APPLESS_MAIN(CommandLineTest)
#include "tst_command-line.moc"
