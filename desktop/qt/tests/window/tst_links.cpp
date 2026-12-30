// SPDX-License-Identifier: GPL-3.0-or-later
#include "client-for-tests.h"
#include "links.h"
#include "window-for-tests.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusObjectPath>

using namespace Qt::StringLiterals;
using namespace krtek;

class Portal : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.OpenURI")

public:
    QStringList opened;
    QString window;

public slots:
    Q_SCRIPTABLE QDBusObjectPath OpenURI(const QString &parentWindow, const QString &url,
                                         const QVariantMap &) {
        opened << url;
        window = parentWindow;
        return QDBusObjectPath(u"/request"_s);
    }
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
        QVERIFY(bus.registerObject(u"/org/freedesktop/portal/desktop"_s, &portal,
                                   QDBusConnection::ExportScriptableSlots));
        QVERIFY(bus.registerService(u"org.freedesktop.portal.Desktop"_s));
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

        auto answer = QDBusMessage::createSignal(u"/request"_s, u"org.freedesktop.portal.Request"_s,
                                                 u"Response"_s);
        answer << 0u << QVariantMap();
        QCOMPARE(window.claims, 2);
        QTRY_VERIFY(bus.send(answer) && window.claims == 0);

        links.openFile(u"/tmp/a #1.log"_s);
        QCOMPARE(withProgram.last(), QUrl(u"file:///tmp/a %231.log"_s));
        QCOMPARE(portal.opened.size(), 2);
    }
};

QTEST_GUILESS_MAIN(LinksTest)
#include "tst_links.moc"
