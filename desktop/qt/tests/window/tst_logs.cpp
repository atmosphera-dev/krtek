// SPDX-License-Identifier: GPL-3.0-or-later
// A whole session with everything that a user wants to keep to themselves, while the app and Qt say as much
// as they can. Nothing of it may be in the log.
#include "app-for-tests.h"
#include "logs.h"
#include "wireguard-controller.h"

#include <QLoggingCategory>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;
using namespace krtek;
using networks::WireGuardStep;

namespace {

const QString accountNumber = u"1234123412341234"_s;
const QByteArray key = QByteArray("canarycanarycanarycanarycanaryca").toBase64();
const QByteArray configuration =
    "[Interface]\nPrivateKey = " + key +
    "\nAddress = 10.9.0.2/32\nDNS = 10.9.0.1\n[Peer]\nPublicKey = " + key +
    "\nAllowedIPs = 10.9.0.0/24\nEndpoint = home.example.net:51820\n";

QtMessageHandler defaultHandler = nullptr;
QString console;
qsizetype talkative = 0;

// Everything of Qt would look like a warning to test-env, so only what is one goes on.
void listen(QtMsgType type, const QMessageLogContext &context, const QString &text) {
    if (QByteArrayView(context.category).startsWith("krtek."))
        console += text + u'\n';
    if (type == QtDebugMsg || type == QtInfoMsg)
        ++talkative;
    else
        defaultHandler(type, context, text);
}

// It can be behind a label or in quotes, and grouped.
QStringList foundIn(const QString &text) {
    QStringList found;
    for (const QString &secret :
         {accountNumber, u"1234 1234 1234 1234"_s, QString::fromLatin1(key), u"canary"_s,
          u"10.9.0."_s, u"home.example.net"_s, u"home.arpa"_s, u"my-secret-wifi"_s, u"51820"_s}) {
        if (text.contains(secret, Qt::CaseInsensitive))
            found << secret;
    }
    return found;
}

} // namespace

class LogsTest : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { defaultHandler = qInstallMessageHandler(listen); }
    void cleanupTestCase() { qInstallMessageHandler(defaultHandler); }

    void goesOnWithoutAFile() {
        const QTemporaryDir folder;
        QFile inTheWay(folder.filePath(u"logs"_s));
        QVERIFY(inTheWay.open(QFile::WriteOnly));
        console.clear();
        {
            const app::Logs logs(inTheWay.fileName());
            const QLoggingCategory category("krtek.test");
            qCInfo(category) << "one";
            qCWarning(category) << "two";
        }
        const QStringList lines = console.split(u'\n', Qt::SkipEmptyParts);
        console.clear();
        QCOMPARE(lines.size(), 3);
        QVERIFY2(lines.first().startsWith(u"There is no log file: "_s), qPrintable(lines.first()));
        QCOMPARE(lines.sliced(1), (QStringList{u"one"_s, u"two"_s}));
    }

    void tellsNothingAboutTheUser() {
        const QTemporaryDir folder;
        {
            const app::Logs logs(folder.path());
            QLoggingCategory::setFilterRules(u"*=true\nqt.scenegraph.*=false"_s);
            liveThrough();
            if (QTest::currentTestFailed())
                return;
            QLoggingCategory::setFilterRules({});
        }
        QFile file(folder.filePath(u"frontend-main.log"_s));
        QVERIFY(file.open(QFile::ReadOnly));
        const QString text = QString::fromUtf8(file.readAll());
        // It has really heard all of it.
        QVERIFY(talkative > 1000);
        for (const auto &expected :
             {u"[info] Connected to the service"_s, u"[info] Logging in"_s,
              u"[warning] Logging out failed: No [REDACTED ACCOUNT NUMBER] with [REDACTED KEY]"_s,
              u"[warning] No connection to the service"_s})
            QVERIFY2(text.contains(expected), qPrintable(expected + u" is not in "_s + text));
        QCOMPARE(foundIn(text), QStringList());
        // What the service has said in an error is the only thing that the app passes on.
        console.remove(u"No "_s + accountNumber + u" with "_s + QString::fromLatin1(key));
        QCOMPARE(foundIn(console), QStringList());
    }

private:
    void liveThrough() {
        AppForTests app(u"logged-out"_s);
        app.session.navigation.push(Route::Login);
        app.waitFor(u"Account number"_s);
        app.fill(u"Account number"_s, accountNumber);
        app.press(Qt::Key_Return);
        QTRY_VERIFY(app.session.account.isLoggedIn());
        QCOMPARE(app.session.account.number(), accountNumber);

        // As text, which is refused once, and then saved with everything around it.
        app::WireGuardController page(app.session);
        page.paste();
        page.noteText(QString::fromUtf8(configuration));
        app.service.failNext(u"PreviewHomeImport"_s, u"INTERNAL"_s,
                             QString::fromUtf8(configuration));
        page.reviewText(QString::fromUtf8(configuration));
        QTRY_VERIFY(!page.isReading());
        QCOMPARE(page.step(), WireGuardStep::Paste);
        page.noteText(QString::fromUtf8(configuration));
        page.reviewText(QString::fromUtf8(configuration));
        QTRY_COMPARE(page.step(), WireGuardStep::Review);
        page.setUsesSplitDns(true);
        page.splitDns()->domains()->edit(0, u"home.arpa"_s);
        page.save();
        QTRY_COMPARE(page.step(), WireGuardStep::Tunnel);

        app.session.connection.connectTunnel();
        QTRY_COMPARE(app.session.connection.state().phase, tunnel::Phase::Connected);
        app.service.failNext(u"LogoutAccount"_s, u"INTERNAL"_s,
                             u"No "_s + accountNumber + u" with "_s + QString::fromLatin1(key));
        QVERIFY(!waitFor(app.session.account.logOut(account::LogoutSource::LogoutButton)));
        QVERIFY(waitFor(app.session.account.logOut(account::LogoutSource::LogoutButton)));
        app.service.kill();
        QTRY_VERIFY(!app.session.client.isConnected());
    }
};

QTEST_MAIN(LogsTest)
#include "tst_logs.moc"
