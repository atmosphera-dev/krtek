// SPDX-License-Identifier: GPL-3.0-or-later
// "User interface settings", "Select language", "App info" and "What's new". The cases of
// user-interface-settings.spec.ts.
#include "page-steps.h"

#include <QFontDatabase>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

void openInterface(AppForTests &app) {
    openSettings(app);
    openRow(app, u"User interface settings"_s, Route::UserInterfaceSettings);
}

void openLanguages(AppForTests &app) {
    openInterface(app);
    openRow(app, u"Language"_s, Route::SelectLanguage);
}

void openAppInfo(AppForTests &app) {
    openSettings(app);
    openRow(app, u"App info"_s, Route::AppInfo);
}

QRectF placeOf(AppForTests &app, const QString &name) {
    const auto *item = app.control(name);
    return item->mapRectToScene(item->boundingRect());
}

QRectF placeOfList(AppForTests &app) {
    const auto *list = app.items(u"ScrollArea"_s).last();
    return list->mapRectToScene(list->boundingRect());
}

} // namespace

class InterfacePagesTest : public QObject {
    Q_OBJECT

private slots:
    void storesEachSwitch_data() {
        QTest::addColumn<QString>("name");
        QTest::addColumn<bool PreferenceValues::*>("value");
        QTest::newRow("notifications")
            << u"Notifications"_s << &PreferenceValues::enableSystemNotifications;
        QTest::newRow("icon") << u"Monochromatic tray icon"_s
                              << &PreferenceValues::monochromaticIcon;
        QTest::newRow("minimized") << u"Start minimized"_s << &PreferenceValues::startMinimized;
    }
    void storesEachSwitch() {
        QFETCH(QString, name);
        QFETCH(bool PreferenceValues::*, value);
        AppForTests app;
        openInterface(app);
        const bool before = PreferenceValues().*value;
        QCOMPARE(app.isChecked(name), before);
        QVERIFY(!app.description(name).isEmpty());
        const auto rows = placesOf(app, u"SwitchRow"_s);
        app.click(name, QAccessible::CheckBox);
        QCOMPARE(app.isChecked(name), !before);
        QCOMPARE(placesOf(app, u"SwitchRow"_s), rows);
        // The next start of the app reads it from the file.
        QCOMPARE(Preferences().values().*value, !before);
        // Nothing reaches the old map, and its setting stays in the file.
        QVERIFY(!app.has(u"Animate map"_s));
        QVERIFY(Preferences().values().animateMap);
    }

    void startsMinimizedOnlyWithAWindowOfItsOwn() {
        AppForTests app({.preferences = [](auto &values) { values.unpinnedWindow = false; }});
        openInterface(app);
        QVERIFY(!app.has(u"Start minimized"_s));
    }

    void changesTheLanguageAtOnce() {
        AppForTests app(u"connected"_s);
        openInterface(app);
        QCOMPARE(app.description(u"Language"_s), u"System default"_s);
        openRow(app, u"Language"_s, Route::SelectLanguage);
        QCOMPARE(app.items(u"OptionRow"_s).size(), 22);
        app.click(u"Deutsch"_s);
        // The page itself, and the column on the left.
        app.waitFor(u"Verbunden"_s);
        QTRY_VERIFY(app.has(
            app.session.catalog.text(translatable("select-language-nav", "Select language"))));
        QVERIFY(!app.has(u"Connected"_s));
        QCOMPARE(Preferences().values().preferredLocale, u"de"_s);
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::UserInterfaceSettings);
        const auto values = app.items(u"ActionRow"_s);
        QCOMPARE(values.size(), 1);
        QCOMPARE(values.first()->property("value").toString(), u"Deutsch"_s);
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::Settings);
        QVERIFY(app.has(u"Einstellungen"_s));
        app.preferences.change([](auto &changed) { changed.preferredLocale = u"en"_s; });
        QTRY_VERIFY(app.has(u"Connected"_s));
    }

    void worksWithTheKeysOfAList() {
        AppForTests app;
        openLanguages(app);
        const auto chosen = [&app] { return app.preferences.values().preferredLocale; };
        app.press(Qt::Key_Tab);
        QTRY_COMPARE(app.focusName(), u"System default"_s);
        app.press(Qt::Key_Down);
        app.press(Qt::Key_Down);
        QCOMPARE(app.focusName(), u"Deutsch"_s);
        QCOMPARE(chosen(), u"system"_s);
        app.press(Qt::Key_End);
        QCOMPARE(app.focusName(), u"繁體中文"_s);
        QVERIFY(placeOfList(app).contains(placeOf(app, u"繁體中文"_s)));
        app.press(Qt::Key_Up);
        app.press(Qt::Key_Space);
        QCOMPARE(chosen(), u"zh-CN"_s);
        // With the letters as they are written there, whatever the language of the system is.
        QCOMPARE(QFontDatabase::applicationFallbackFontFamilies(QChar::Script_Han).value(0),
                 u"Noto Sans CJK SC"_s);
        // The list is one stop.
        app.press(Qt::Key_Tab);
        QTRY_VERIFY(app.route() == Route::SelectLanguage && app.focusName() != u"简体中文"_s);
    }

    void opensAtTheChosenLanguage_data() {
        QTest::addColumn<QSize>("size");
        QTest::newRow("large") << QSize(800, 640);
        QTest::newRow("small") << QSize(640, 480);
    }
    void opensAtTheChosenLanguage() {
        QFETCH(QSize, size);
        AppForTests app({.preferences = [](auto &values) { values.preferredLocale = u"sv"_s; }});
        app.resize(size);
        app.session.navigation.push(Route::SelectLanguage);
        waitForPage(app, Route::SelectLanguage);
        const auto row = placeOf(app, u"Svenska"_s);
        QCOMPARE(qRound(row.center().y()), qRound(placeOfList(app).center().y()));
        // The first ones can't be in the middle.
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::Main);
        app.preferences.change([](auto &values) { values.preferredLocale = u"da"_s; });
        app.session.navigation.push(Route::SelectLanguage);
        waitForPage(app, Route::SelectLanguage);
        QCOMPARE(app.items(u"ScrollArea"_s).last()->property("contentY").toReal(), 0.0);
    }

    void comesBackToTheTopOfTheLanguages() {
        AppForTests app({.preferences = [](auto &values) { values.preferredLocale = u"sv"_s; }});
        app.resize(QSize(640, 480));
        app.session.navigation.push(Route::SelectLanguage);
        waitForPage(app, Route::SelectLanguage);
        const auto position = [&app] {
            return app.items(u"ScrollArea"_s).last()->property("contentY").toReal();
        };
        QVERIFY(position() > 0);
        app.items(u"ScrollArea"_s).last()->setProperty("contentY", 0);
        // The buttons have their names in Swedish.
        app.session.navigation.push(Route::Settings);
        waitForPage(app, Route::Settings);
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::SelectLanguage);
        QCOMPARE(position(), 0.0);
    }

    // The old app compared the settings with themselves, and never asked again.
    void looksForUpdatesAgainWithTheBetaProgram() {
        AppForTests app;
        openAppInfo(app);
        const auto rows = placesOf(app, u"ActionRow"_s);
        for (const bool on : {true, false}) {
            app.service.takeCalls();
            app.click(u"Beta program"_s, QAccessible::CheckBox);
            QTRY_COMPARE(app.isChecked(u"Beta program"_s), on);
            app.waitForRequest(u"GetVersionInfo"_s);
        }
        // A new version comes last, so nothing above it moves.
        QVERIFY(!app.has(u"Update available"_s));
        const auto beta = placeOf(app, u"Beta program"_s);
        app.showScene(u"upgrade-available"_s);
        app.waitFor(u"Update available"_s);
        QCOMPARE(app.description(u"Update available"_s), u"2027.1, Opens externally"_s);
        QCOMPARE(placeOf(app, u"Beta program"_s), beta);
        QCOMPARE(placesOf(app, u"ActionRow"_s).first(rows.size()), rows);
        app.click(u"Update available"_s, QAccessible::Button);
        QTRY_COMPARE(app.openedLinks,
                     QList<QUrl>{QUrl(u"https://github.com/atmosphera-dev/krtek/releases"_s)});
        QCOMPARE(app.route(), Route::AppInfo);
    }

    void aBetaVersionHasNoSwitch() {
        AppForTests app({.version = u"2026.5-beta1"_s});
        openAppInfo(app);
        QVERIFY(app.has(u"Version: 2026.5-beta1"_s));
        QVERIFY(!app.isEnabled(u"Beta program"_s));
        QCOMPARE(app.description(u"Beta program"_s),
                 u"This option is unavailable while using a beta version."_s);
    }

    void saysWhenTheServiceIsOfAnotherVersion() {
        AppForTests app({.version = u"2020.1"_s});
        openAppInfo(app);
        QCOMPARE(app.description(u"Version: 2020.1"_s),
                 u"App is out of sync. Please quit and restart."_s);
        openRow(app, u"Report a problem"_s, Route::ProblemReport);
    }

    void showsWhatIsNew() {
        AppForTests app({.version = u"2026.5"_s,
                         .changes = u"Faster.\n[linux] Better here.\n[macOS] Not here."_s});
        openAppInfo(app);
        openRow(app, u"What’s new"_s, Route::Changelog);
        QVERIFY(app.has(u"2026.5"_s, QAccessible::Heading));
        QVERIFY(app.has(u"Faster."_s, QAccessible::ListItem));
        QVERIFY(app.has(u"Better here."_s, QAccessible::ListItem));
        QVERIFY(!app.has(u"Not here."_s));
        QVERIFY(!app.has(u"No updates or changes were made in this release for this platform."_s));
    }

    void readsChangesFromTheKeyboard() {
        const auto entry = u"Path <b>&</b> /"_s + QString(180, u'x');
        const auto changes = u"First.\n"_s + (entry + u'\n').repeated(12) + u"Last."_s;
        AppForTests app({.version = u"2026.5"_s, .changes = changes});
        app.resize({640, 480});
        openAppInfo(app);
        openRow(app, u"What’s new"_s, Route::Changelog);
        QVERIFY(app.has(u"What’s new"_s, QAccessible::Heading));
        QVERIFY(app.has(u"2026.5"_s, QAccessible::Heading));
        QVERIFY(app.has(u"Back"_s, QAccessible::Button));
        QVERIFY(app.has(entry, QAccessible::ListItem));
        QVERIFY(app.has(u"Last."_s, QAccessible::ListItem));
        const auto title = placeOf(app, u"What’s new"_s);
        const auto back = placeOf(app, u"Back"_s);
        const auto view = placeOfList(app);
        QVERIFY(view.contains(placeOf(app, u"First."_s)));
        QVERIFY(!view.intersects(placeOf(app, u"Last."_s)));
        const auto *row = app.control(entry, QAccessible::ListItem);
        QCOMPARE(row->property("textFormat").toInt(), int(Qt::PlainText));
        QVERIFY(row->property("contentWidth").toReal() <= row->width() + 1);
        for (int page = 0; page < 12; ++page)
            app.press(Qt::Key_PageDown);
        QVERIFY(view.contains(placeOf(app, u"Last."_s)));
        QCOMPARE(placeOf(app, u"What’s new"_s), title);
        QCOMPARE(placeOf(app, u"Back"_s), back);
        for (int page = 0; page < 12; ++page)
            app.press(Qt::Key_PageUp);
        QVERIFY(view.contains(placeOf(app, u"First."_s)));
        app.press(Qt::Key_Escape);
        waitForPage(app, Route::AppInfo);
        QCOMPARE(app.focusName(), u"App info"_s);
        app.press(Qt::Key_Tab);
        QCOMPARE(app.focusName(), u"What’s new"_s);
    }

    void showsAShortChange() {
        AppForTests app({.changes = u"Faster."_s});
        openAppInfo(app);
        openRow(app, u"What’s new"_s, Route::Changelog);
        QVERIFY(app.has(u"Faster."_s, QAccessible::ListItem));
        const auto first = placeOf(app, u"Faster."_s);
        QVERIFY(placeOfList(app).contains(first));
        app.press(Qt::Key_PageDown);
        QCOMPARE(placeOf(app, u"Faster."_s), first);
    }

    void saysWhenNothingIsNew() {
        AppForTests app({.changes = u"[windows] Not here."_s});
        openAppInfo(app);
        openRow(app, u"What’s new"_s, Route::Changelog);
        QVERIFY(app.has(u"No updates or changes were made in this release for this platform."_s,
                        QAccessible::StaticText));
        QVERIFY(app.items(u"BulletList"_s).isEmpty());
    }
};

QTEST_MAIN(InterfacePagesTest)
#include "tst_interface-pages.moc"
