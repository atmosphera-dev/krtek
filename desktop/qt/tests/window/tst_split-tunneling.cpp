// SPDX-License-Identifier: GPL-3.0-or-later
// Apps that keep out of the tunnel. The cases of linux-split-tunneling.spec.ts.
#include "app-for-tests.h"
#include "apps-for-tests.h"
#include "file-portal.h"

#include <QSemaphore>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

const QString searchField = u"Search for..."_s;
const QString findAnother = u"Find another app"_s;
const QString learnMore = u"Click here to learn more"_s;
const QString notSupported =
    u"To use Split tunneling, please change to a Linux kernel version that supports cgroup v1."_s;
const QString notStarted =
    u"Unable to launch selection. Please try again or send a problem report."_s;
const QString browserWarning =
    u"If it\u2019s already running, close Browser before launching it from here. Otherwise it "
    "might not be excluded from the VPN tunnel."_s;

void addApps(const AppsForTests &apps) {
    apps.addApp("Terminal", "/usr/bin/gnome-terminal", "#544c40");
    apps.addApp("Files", "files --new-window %U", "#4a90d9");
    apps.addApp("Browser", "firefox %u");
    apps.addApp("Missing", "missing");
}

void openPage(AppForTests &app) {
    app.session.navigation.push(Route::SplitTunneling);
    QTRY_VERIFY(app.route() == Route::SplitTunneling && app.items(u"Page"_s).size() == 1);
}

void openPageWithApps(AppForTests &app) {
    openPage(app);
    app.waitFor(u"Files"_s);
}

QStringList shownApps(AppForTests &app) {
    QStringList names;
    for (const auto *row : app.items(u"AppRow"_s))
        names << row->property("name").toString();
    return names;
}

void click(AppForTests &app, const QString &name) {
    app.waitFor(name);
    app.click(name, QAccessible::Button);
}

// The dialog is really gone, not only on its way.
void waitUntilClosed(AppForTests &app, const QString &text) {
    QTRY_VERIFY(!app.has(text, QAccessible::StaticText));
}

// On a computer that can't exclude apps.
AppForTests::Options unsupported() {
    return {.prepareService = [](FakeService &service) {
        service.control(u"answer"_s, {{u"call"_s, u"SplitTunnelIsSupported"_s},
                                      {u"type"_s, u"BoolValue"_s},
                                      {u"value"_s, false},
                                      {u"times"_s, 99}});
    }};
}

} // namespace

class SplitTunnelingTest : public QObject {
    Q_OBJECT

private slots:
    void listsTheApps() {
        const AppsForTests apps;
        addApps(apps);
        apps.add(u"share/icons/hicolor/scalable/apps/missing.svg"_s, "This is no picture");
        AppForTests app;
        openPageWithApps(app);
        QCOMPARE(shownApps(app),
                 (QStringList{u"Browser"_s, u"Files"_s, u"Missing"_s, u"Terminal"_s}));
        QVERIFY(app.has(u"Split tunneling"_s, QAccessible::Heading));
        QVERIFY(app.has(u"Click on an app to launch it. Its traffic will bypass the VPN tunnel "
                        "until you close it."_s));
        QVERIFY(!app.has(learnMore));
        // Only those that have a picture, drawn from its file.
        QStringList withPicture;
        for (const auto *row : app.items(u"AppRow"_s)) {
            if (!row->property("picture").toUrl().isEmpty())
                withPicture << row->property("name").toString();
        }
        QCOMPARE(withPicture, (QStringList{u"Files"_s, u"Terminal"_s}));
        auto *row = app.control(u"Files"_s);
        const auto place = row->mapRectToScene(QRectF(0, 0, row->height(), row->height()));
        const auto color = [&] {
            return app.window.grabWindow().pixelColor(place.center().toPoint() + QPoint(6, 0));
        };
        QTRY_COMPARE(color(), QColor(0x4a, 0x90, 0xd9));
    }

    void waitsForTheList() {
        QSemaphore mayRead;
        AppForTests app({.apps = {.read = [&mayRead](const QString &language) {
                             mayRead.acquire();
                             return QList{desktop::App{.path = language, .name = u"Late"_s}};
                         }}});
        openPage(app);
        QCOMPARE(app.items(u"Spinner"_s).size(), 1);
        mayRead.release();
        app.waitFor(u"Late"_s);
        QVERIFY(app.items(u"Spinner"_s).isEmpty());
        // In the language of the app.
        QCOMPARE(app.items(u"AppRow"_s).first()->property("key"), u"en"_s);
    }

    void searches() {
        const AppsForTests apps;
        addApps(apps);
        AppForTests app;
        openPageWithApps(app);
        app.fill(searchField, u"i"_s);
        QTRY_COMPARE(shownApps(app), (QStringList{u"Files"_s, u"Missing"_s, u"Terminal"_s}));
        app.type(u"NAL"_s);
        QTRY_COMPARE(shownApps(app), QStringList{u"Terminal"_s});
        app.type(u"x"_s);
        app.waitFor(u"No result for iNALx."_s);
        QVERIFY(app.has(u"Try a different search."_s));
        QVERIFY(shownApps(app).isEmpty());
        QVERIFY(app.takeAnnouncements().contains(u"No result for iNALx."_s));
        click(app, u"Clear"_s);
        QTRY_COMPARE(shownApps(app).size(), 4);
        QVERIFY(!app.has(u"Try a different search."_s));
    }

    void startsAnApp() {
        const AppsForTests apps;
        addApps(apps);
        AppForTests app;
        openPageWithApps(app);
        click(app, u"Files"_s);
        QCOMPARE(apps.waitForStarted(), "files|--new-window|");
        // With the keyboard too.
        app.press(Qt::Key_Return);
        QCOMPARE(apps.waitForStarted(), "files|--new-window|");
    }

    void saysWhenAnAppDoesNotStart() {
        const AppsForTests apps;
        addApps(apps);
        apps.addApp("Broken", "broken \"no end");
        AppForTests app;
        openPageWithApps(app);
        click(app, u"Missing"_s);
        app.waitFor(notStarted);
        QCOMPARE(apps.takeStarted(), "missing|");
        QCOMPARE(app.focusName(), u"Close"_s);
        click(app, u"Close"_s);
        waitUntilClosed(app, notStarted);
        QCOMPARE(app.focusName(), u"Missing"_s);

        click(app, u"Broken"_s);
        const QString noCommand = u"Unable to launch selection. Please send a problem report."_s;
        app.waitFor(noCommand);
        app.press(Qt::Key_Escape);
        waitUntilClosed(app, noCommand);
        QCOMPARE(app.route(), Route::SplitTunneling);
        QCOMPARE(apps.takeStarted(), "");
    }

    void warnsAboutAnAppThatMayRun() {
        const AppsForTests apps;
        addApps(apps);
        AppForTests app;
        openPageWithApps(app);
        click(app, u"Browser"_s);
        app.waitFor(browserWarning);
        QCOMPARE(app.focusName(), u"Cancel"_s);
        click(app, u"Cancel"_s);
        waitUntilClosed(app, browserWarning);
        QCOMPARE(apps.takeStarted(), "");

        click(app, u"Browser"_s);
        click(app, u"Launch"_s);
        QCOMPARE(apps.waitForStarted(), "firefox|");
        waitUntilClosed(app, browserWarning);
    }

    void keepsAQuestionWhenAnotherAppDoesNotStart() {
        const AppsForTests apps;
        addApps(apps);
        apps.addProgram(u"krtek-exclude"_s,
                        "echo \"$1\" >>\"$APPS_FOR_TESTS/started\"\n"
                        "while [ -e \"$APPS_FOR_TESTS/wait\" ]; do sleep 0.05; done\n"
                        "echo \"$1\" >>\"$APPS_FOR_TESTS/ended\"\n"
                        "exit 1\n");
        apps.add(u"wait"_s, " ");
        AppForTests app;
        openPageWithApps(app);
        click(app, u"Missing"_s);
        QCOMPARE(apps.waitForStarted(), "missing\n");
        click(app, u"Browser"_s);
        app.waitFor(browserWarning);
        QFile::remove(apps.path(u"wait"_s));
        QTRY_COMPARE(apps.read(u"ended"_s), "missing\n");
        // Long enough for the app to hear of it.
        QTest::qWait(300);
        QVERIFY(app.has(browserWarning) && app.has(u"Launch"_s));
        // It is said once the user has answered.
        click(app, u"Cancel"_s);
        app.waitFor(notStarted);
        click(app, u"Close"_s);
        waitUntilClosed(app, notStarted);
        QCOMPARE(apps.takeStarted(), "");
    }

    void refusesAnAppThatStartsElsewhere() {
        const AppsForTests apps;
        addApps(apps);
        AppForTests app;
        openPageWithApps(app);
        click(app, u"Terminal"_s);
        const QString text =
            u"Terminal is problematic and can\u2019t be excluded from the VPN tunnel."_s;
        app.waitFor(text);
        QVERIFY(!app.has(u"Launch"_s));
        QCOMPARE(app.focusName(), u"Back"_s);
        // The one in the dialog, not the one of the page.
        app.press(Qt::Key_Return);
        waitUntilClosed(app, text);
        QCOMPARE(app.route(), Route::SplitTunneling);
        QCOMPARE(apps.takeStarted(), "");
    }

    void startsAChosenFile() {
        const AppsForTests apps;
        addApps(apps);
        apps.add(u"other.desktop"_s, "[Desktop Entry]\nType=Application\nName=Other\n"
                                     "Exec=other -x %f\n");
        const PortalOnBus desktop;
        AppForTests app;
        openPageWithApps(app);
        // The user cancels.
        click(app, findAnother);
        QTRY_VERIFY(app.isEnabled(findAnother) && !app.session.fileChooser.isOpen());
        QTRY_COMPARE(app.focusName(), findAnother);
        QCOMPARE(apps.takeStarted(), "");

        desktop.portal->file = u"/opt/My app"_s;
        click(app, findAnother);
        QCOMPARE(apps.waitForStarted(), "/opt/My app|");
        desktop.portal->file = apps.path(u"other.desktop"_s);
        click(app, findAnother);
        QCOMPARE(apps.waitForStarted(), "other|-x|");
        desktop.portal->file = u"/opt/missing"_s;
        click(app, findAnother);
        app.waitFor(notStarted);
    }

    // S44.9
    void takesNoClicksWhileTheFileDialogIsOpen() {
        const AppsForTests apps;
        addApps(apps);
        const PortalOnBus desktop;
        desktop.portal->keepsWaiting = true;
        AppForTests app;
        openPageWithApps(app);
        click(app, findAnother);
        QTRY_COMPARE(app.focusName(), u"Split tunneling"_s);
        click(app, u"Files"_s);
        click(app, u"Browser"_s);
        QTest::qWait(100);
        QVERIFY(!app.has(browserWarning));
        QCOMPARE(apps.takeStarted(), "");
        // The way out stays open.
        click(app, u"Back"_s);
        QTRY_COMPARE(app.route(), Route::Main);
    }

    void opensADialogOfItsOwnWithoutAPortal() {
        const AppsForTests apps;
        addApps(apps);
        AppForTests app;
        openPageWithApps(app);
        click(app, findAnother);
        auto *loader =
            app.items(u"SplitTunnelingPage"_s).first()->findChild<QObject *>(u"own-file-dialog"_s);
        QVERIFY(loader);
        QObject *dialog = nullptr;
        QTRY_VERIFY((dialog = loader->property("item").value<QObject *>()));
        QVERIFY(dialog->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(dialog, "reject"));
        app.window.requestActivate();
        QTRY_COMPARE(app.focusName(), findAnother);
        QCOMPARE(apps.takeStarted(), "");
    }

    void saysWhenItIsNotSupported() {
        const AppsForTests apps;
        addApps(apps);
        AppForTests app(unsupported());
        openPageWithApps(app);
        QVERIFY(app.has(u"Split tunneling is not supported by your system."_s));
        QCOMPARE(shownApps(app).size(), 4);
        QVERIFY(!app.isEnabled(searchField));
        QVERIFY(!app.isEnabled(findAnother));

        click(app, learnMore);
        app.waitFor(notSupported);
        click(app, u"Got it!"_s);
        waitUntilClosed(app, notSupported);

        for (const auto &name : {u"Browser"_s, u"Files"_s}) {
            click(app, name);
            app.waitFor(notSupported);
            click(app, u"Got it!"_s);
            waitUntilClosed(app, notSupported);
        }
        QCOMPARE(apps.takeStarted(), "");
    }

    // Only the text above the search differs, and it has room for both.
    void nothingMovesWhenItIsNotSupported() {
        const AppsForTests apps;
        addApps(apps);
        const auto places = [](AppForTests &app) {
            QList<QList<QRectF>> all;
            for (const auto &size : {QSize(800, 640), QSize(640, 480)}) {
                app.resize(size);
                QList<QRectF> rects;
                for (const auto &name : {searchField, u"Browser"_s, u"Files"_s, u"Missing"_s,
                                         u"Terminal"_s, findAnother}) {
                    const auto *item = app.control(name);
                    rects << item->mapRectToScene(QRectF({}, item->size()));
                }
                all << rects;
            }
            return all;
        };
        AppForTests app;
        openPageWithApps(app);
        AppForTests other(unsupported());
        openPageWithApps(other);
        QVERIFY(other.has(learnMore));
        QCOMPARE(places(other), places(app));
    }
};

QTEST_MAIN(SplitTunnelingTest)
#include "tst_split-tunneling.moc"
