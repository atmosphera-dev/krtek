// SPDX-License-Identifier: GPL-3.0-or-later
// The file dialog of the desktop, when the portal behind it goes away.
#include "file-chooser.h"

#include <QDBusObjectPath>
#include <QTest>

using namespace Qt::StringLiterals;
using krtek::app::FileChooser;

namespace {

const QString portalName = u"org.freedesktop.portal.Desktop"_s;
const QString portalPath = u"/org/freedesktop/portal/desktop"_s;

// Takes the question and shows its dialog, and never gets to an answer.
class SilentPortal : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.FileChooser")

public:
    int questions = 0;

public slots:
    Q_SCRIPTABLE QDBusObjectPath OpenFile(const QString &, const QString &, const QVariantMap &) {
        ++questions;
        return QDBusObjectPath(portalPath + u"/request/1"_s);
    }
};

} // namespace

class FileChooserTest : public QObject {
    Q_OBJECT

private slots:
    void asksAgainAfterThePortalWentAway() {
        // Another program, as far as the bus can tell.
        auto bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"portal"_s);
        SilentPortal portal;
        QVERIFY(bus.registerObject(portalPath, &portal, QDBusConnection::ExportScriptableSlots));
        FileChooser chooser(QDBusConnection::sessionBus());
        for (const int times : {1, 2}) {
            QVERIFY(bus.registerService(portalName));
            std::optional<FileChooser::Outcome> outcome;
            QVERIFY(chooser.open(
                [&outcome](FileChooser::Outcome how, const QString &) { outcome = how; }));
            QTRY_COMPARE(portal.questions, times);
            QVERIFY(!outcome);
            QVERIFY(bus.unregisterService(portalName));
            QTRY_COMPARE(outcome, FileChooser::Outcome::Cancelled);
            QVERIFY(!chooser.isOpen());
        }
    }
};

QTEST_GUILESS_MAIN(FileChooserTest)
#include "tst_file-chooser.moc"
