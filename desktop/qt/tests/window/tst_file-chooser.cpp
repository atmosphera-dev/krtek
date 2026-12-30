// SPDX-License-Identifier: GPL-3.0-or-later
// The file dialog of the desktop: whose it is, and when the portal behind it goes away.
#include "file-chooser.h"
#include "window-for-tests.h"

#include <QDBusArgument>
#include <QDBusObjectPath>
#include <QDir>
#include <QFile>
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
    QString window;
    QVariantMap options;

public slots:
    Q_SCRIPTABLE QDBusObjectPath OpenFile(const QString &parentWindow, const QString &,
                                          const QVariantMap &asked) {
        ++questions;
        window = parentWindow;
        options = asked;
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
        WindowForTests window;
        FileChooser chooser(QDBusConnection::sessionBus(), window.claimWindow());
        for (const int times : {1, 2}) {
            QVERIFY(bus.registerService(portalName));
            std::optional<FileChooser::Outcome> outcome;
            QVERIFY(chooser.open(
                [&outcome](FileChooser::Outcome how, const QString &) { outcome = how; }));
            QTRY_COMPARE(portal.questions, times);
            QCOMPARE(portal.window, window.name);
            // Valid for as long as the dialog can be open.
            QCOMPARE(window.claims, 1);
            QVERIFY(!outcome);
            QCOMPARE(portal.options.keys(), (QStringList{u"current_folder"_s, u"handle_token"_s}));
            QCOMPARE(portal.options[u"current_folder"_s].toByteArray(),
                     QFile::encodeName(QDir::homePath()).append('\0'));
            QVERIFY(bus.unregisterService(portalName));
            QTRY_COMPARE(outcome, FileChooser::Outcome::Cancelled);
            QVERIFY(!chooser.isOpen());
            QTRY_COMPARE(window.claims, 0);
        }
    }

    // The compositor names the window a moment later.
    void waitsForTheNameOfTheWindow() {
        auto bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"portal"_s);
        SilentPortal portal;
        QVERIFY(bus.registerObject(portalPath, &portal, QDBusConnection::ExportScriptableSlots));
        QVERIFY(bus.registerService(portalName));
        WindowForTests window;
        window.isLate = true;
        FileChooser chooser(QDBusConnection::sessionBus(), window.claimWindow());
        QVERIFY(chooser.open([](FileChooser::Outcome, const QString &) {}));
        QVERIFY(chooser.isOpen());
        QVERIFY(!chooser.open([](FileChooser::Outcome, const QString &) {}));
        QCOMPARE(portal.questions, 0);
        window.tell();
        QTRY_COMPARE(portal.questions, 1);
        QCOMPARE(portal.window, window.name);
        bus.unregisterService(portalName);
    }

    void namesNoWindowThatIsNotThere() {
        QString name = u"none yet"_s;
        QVERIFY(!krtek::app::ParentWindow().claim([&](const QString &said) { name = said; }));
        QCOMPARE(name, QString());
        QCOMPARE(krtek::app::x11WindowName(0x2a00007), u"x11:2a00007"_s);
    }

    void asksForOneTypeOfFile() {
        auto bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"portal"_s);
        SilentPortal portal;
        QVERIFY(bus.registerObject(portalPath, &portal, QDBusConnection::ExportScriptableSlots));
        QVERIFY(bus.registerService(portalName));
        WindowForTests window;
        FileChooser chooser(QDBusConnection::sessionBus(), window.claimWindow());
        QVERIFY(chooser.open(
            [](FileChooser::Outcome, const QString &) {},
            {.acceptText = u"Import"_s, .typeName = u"Settings"_s, .pattern = u"*.json"_s}));
        QTRY_COMPARE(portal.questions, 1);
        QCOMPARE(portal.options[u"accept_label"_s], u"Import"_s);
        const auto filters = portal.options[u"filters"_s].value<QDBusArgument>();
        QCOMPARE(filters.currentSignature(), u"a(sa(us))"_s);
        QString name;
        QString pattern;
        uint kind = 1;
        filters.beginArray();
        filters.beginStructure();
        filters >> name;
        filters.beginArray();
        filters.beginStructure();
        filters >> kind >> pattern;
        filters.endStructure();
        filters.endArray();
        filters.endStructure();
        filters.endArray();
        QCOMPARE(name, u"Settings"_s);
        QCOMPARE(kind, 0u); // a pattern, and no MIME type
        QCOMPARE(pattern, u"*.json"_s);
        bus.unregisterService(portalName);
    }
};

QTEST_GUILESS_MAIN(FileChooserTest)
#include "tst_file-chooser.moc"
