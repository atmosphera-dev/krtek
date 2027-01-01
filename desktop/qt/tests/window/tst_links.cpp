// SPDX-License-Identifier: GPL-3.0-or-later
#include "client-for-tests.h"
#include "links.h"
#include "window-for-tests.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusObjectPath>

using namespace Qt::StringLiterals;
using namespace krtek;

// Of the portal alone, as if it was another program: Qt answers calls within one connection by itself.
QDBusConnection portalBus() {
    static const auto bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"portal"_s);
    return bus;
}

bool sendAnswer(const QString &path) {
    auto answer =
        QDBusMessage::createSignal(path, u"org.freedesktop.portal.Request"_s, u"Response"_s);
    answer << 0u << QVariantMap();
    return portalBus().send(answer);
}

class Portal : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.OpenURI")

public:
    QStringList opened;
    QString window;
    // Answers at once, and replies to the question only with `reply()`.
    bool answersFirst = false;

    void reply() const { portalBus().send(m_reply); }

public slots:
    Q_SCRIPTABLE QDBusObjectPath OpenURI(const QString &parentWindow, const QString &url,
                                         const QVariantMap &options, const QDBusMessage &message) {
        opened << url;
        window = parentWindow;
        if (answersFirst) {
            const QDBusObjectPath path(u"/org/freedesktop/portal/desktop/request/%1/%2"_s.arg(
                message.service().mid(1).replace(u'.', u'_'),
                options[u"handle_token"_s].toString()));
            message.setDelayedReply(true);
            m_reply = message.createReply(QVariant::fromValue(path));
            sendAnswer(path.path());
        }
        return QDBusObjectPath(u"/request"_s);
    }

private:
    QDBusMessage m_reply;
};

class LinksTest : public QObject {
    Q_OBJECT

private slots:
    void asksThePortalAndThenAProgram() {
        auto bus = QDBusConnection::sessionBus();
        service::DaemonClient client;
        QList<QUrl> withProgram;
        WindowForTests window;
        app::Links links(client, bus, window.claimWindow(),
                         [&](const QUrl &url) { withProgram << url; });
        const QUrl page(u"https://mullvad.net/account/"_s);
        const auto asked = links.open(page);
        QVERIFY(!asked.isFinished());
        QTRY_COMPARE(withProgram, QList{page});
        QVERIFY(asked.isFinished());
        QTRY_COMPARE(window.claims, 0);

        Portal portal;
        QVERIFY(portalBus().registerObject(u"/org/freedesktop/portal/desktop"_s, &portal,
                                           QDBusConnection::ExportScriptableSlots));
        QVERIFY(portalBus().registerService(u"org.freedesktop.portal.Desktop"_s));
        links.open(page);
        QTRY_COMPARE(portal.opened, QStringList{page.toString()});
        QCOMPARE(withProgram.size(), 1);
        // The user can still be asked with which program.
        QCOMPARE(portal.window, window.name);
        QCOMPARE(window.claims, 1);
        // Without a login the page still opens.
        window.isLate = true;
        const auto askedWithLogin = links.openWithLogin(page);
        // The name of the window comes later, and the portal is only asked then.
        QTRY_COMPARE(window.claims, 2);
        QTest::qWait(50);
        QVERIFY(!askedWithLogin.isFinished());
        QCOMPARE(portal.opened.size(), 1);
        window.tell();
        QTRY_VERIFY(askedWithLogin.isFinished());
        QCOMPARE(portal.opened.size(), 2);
        QCOMPARE(portal.opened.last(), u"https://mullvad.net/account/?token="_s);

        QCOMPARE(window.claims, 2);
        QTRY_VERIFY(sendAnswer(u"/request"_s) && window.claims == 0);

        // The answer can come before the reply, and the request is gone by then.
        portal.answersFirst = true;
        window.isLate = false;
        int accepted = 0;
        links.open(page).then(this, [&accepted] { ++accepted; });
        QTRY_COMPARE(portal.opened.size(), 3);
        QTRY_COMPARE(window.claims, 0);
        portal.reply();
        QTRY_COMPARE(accepted, 1);
        QCOMPARE(withProgram.size(), 1);

        links.openFile(u"/tmp/a #1.log"_s);
        QCOMPARE(withProgram.last(), QUrl(u"file:///tmp/a %231.log"_s));
        QCOMPARE(portal.opened.size(), 3);
    }
};

QTEST_GUILESS_MAIN(LinksTest)
#include "tst_links.moc"
