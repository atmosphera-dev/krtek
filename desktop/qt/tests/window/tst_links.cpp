// SPDX-License-Identifier: GPL-3.0-or-later
#include "client-for-tests.h"
#include "links.h"

#include <QDBusConnection>
#include <QDBusObjectPath>

using namespace Qt::StringLiterals;
using namespace krtek;

class Portal : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.OpenURI")

public:
    QStringList opened;

public slots:
    Q_SCRIPTABLE QDBusObjectPath OpenURI(const QString &, const QString &url, const QVariantMap &) {
        opened << url;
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
        app::Links links(client, bus, [&](const QUrl &url) { withProgram << url; });
        const QUrl page(u"https://mullvad.net/account/"_s);
        links.open(page);
        QTRY_COMPARE(withProgram, QList{page});

        Portal portal;
        QVERIFY(bus.registerObject(u"/org/freedesktop/portal/desktop"_s, &portal,
                                   QDBusConnection::ExportScriptableSlots));
        QVERIFY(bus.registerService(u"org.freedesktop.portal.Desktop"_s));
        links.open(page);
        QTRY_COMPARE(portal.opened, QStringList{page.toString()});
        QCOMPARE(withProgram.size(), 1);
        // Without a login the page still opens.
        links.openWithLogin(page);
        QTRY_COMPARE(portal.opened.size(), 2);
        QCOMPARE(portal.opened.last(), u"https://mullvad.net/account/?token="_s);

        links.openFile(u"/tmp/a #1.log"_s);
        QCOMPARE(withProgram.last(), QUrl(u"file:///tmp/a %231.log"_s));
        QCOMPARE(portal.opened.size(), 2);
    }
};

QTEST_GUILESS_MAIN(LinksTest)
#include "tst_links.moc"
