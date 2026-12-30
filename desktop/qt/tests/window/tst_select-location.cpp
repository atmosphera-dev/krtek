// SPDX-License-Identifier: GPL-3.0-or-later
// "Select location" and "Filter". The cases of select-location.spec.ts, and what it leaves out.
#include "filter-controller.h"
#include "page-steps.h"

#include <QJsonArray>

using namespace Qt::StringLiterals;
using namespace krtek;
using locations::Hop;
using relays::LocationId;
using settings::Multihop;
using settings::RelayChoice;

namespace {

const LocationId germany{.country = u"de"_s};
const LocationId berlin1{.country = u"de"_s, .city = u"ber"_s, .hostname = u"de-ber-wg-001"_s};
const LocationId gothenburg{.country = u"se"_s, .city = u"got"_s};

RelayChoice choice(AppForTests &app) {
    return std::get<RelayChoice>(app.session.service.settings().relay);
}

// Every row on the screen, in its order: titles, notes and places.
QStringList rows(AppForTests &app) {
    auto found = app.items(u"LocationRow"_s);
    std::ranges::sort(found, {}, [](const auto *row) { return row->property("index").toInt(); });
    QStringList texts;
    for (const auto *row : found)
        texts << QString(row->property("level").toInt(), u'>') + row->property("text").toString();
    return texts;
}

void change(AppForTests &app, const QJsonObject &settings) {
    app.service.control(u"change_settings"_s, {{u"value"_s, settings}});
}

void open(AppForTests &app, const QStringList &unfolded = {}) {
    openLocations(app);
    QTRY_VERIFY(rows(app).contains(u"Germany"_s) || rows(app).contains(u"Country 30"_s) ||
                rows(app).contains(u"Japan"_s));
    for (const auto &name : unfolded)
        app.click(u"Expand "_s + name);
}

void chooseInMenu(AppForTests &app, const QString &button, const QString &option) {
    app.click(button);
    app.waitFor(option);
    app.click(option, QAccessible::MenuItem);
    QTRY_VERIFY(!app.has(option, QAccessible::MenuItem));
}

void openFilter(AppForTests &app) {
    chooseInMenu(app, u"Open select location menu"_s, u"Filters"_s);
    waitForPage(app, Route::Filter);
}

// The hop that is shown, or the location that is chosen.
bool isMarked(AppForTests &app, const QString &name) {
    return QAccessible::queryAccessibleInterface(app.control(name, QAccessible::Button))
        ->state()
        .checked;
}

qreal topOf(AppForTests &app, const QString &name) {
    return app.control(name)->mapToScene(QPointF()).y();
}

QQuickItem *view(AppForTests &app) {
    return app.items(u"QQuickListView"_s).first();
}

} // namespace

class SelectLocationTest : public QObject {
    Q_OBJECT

private slots:
    void startsWithTheSearch() {
        AppForTests app;
        open(app);
        QCOMPARE(app.focusName(), u"Search locations or servers"_s);
        QTRY_COMPARE(rows(app).mid(4), (QStringList{u"All locations"_s, u"Germany"_s, u"Japan"_s,
                                                    u"Sweden"_s, u"USA"_s}));
        QVERIFY(!app.has(u"Entry"_s));
    }

    void choosesAnExitAndConnects() {
        AppForTests app;
        const auto before = choice(app);
        open(app);
        app.service.takeCalls();
        app.click(u"Connect to Germany"_s);
        waitForPage(app, Route::Main);
        QTRY_COMPARE(app.session.connection.state().phase, tunnel::Phase::Connected);
        const auto calls = app.service.takeCalls();
        QVERIFY(calls.indexOf(u"SetRelaySettings"_s) >= 0);
        QVERIFY(calls.indexOf(u"SetRelaySettings"_s) < calls.indexOf(u"ConnectTunnel"_s));
        auto expected = before;
        expected.location = germany;
        QCOMPARE(choice(app), expected);
    }

    void doesNotConnectToTheOldPlaceWhenSavingFails() {
        AppForTests app;
        open(app);
        app.service.takeCalls();
        app.service.failNext(u"SetRelaySettings"_s, u"INTERNAL"_s);
        app.click(u"Connect to Germany"_s);
        waitForCall(app.service, u"SetRelaySettings"_s);
        waitForPage(app, Route::Main);
        // The next change waits for the one that has failed.
        waitFor(app.session.mullvadSettings.setMtu(0));
        QVERIFY(!app.service.takeCalls().contains(u"ConnectTunnel"_s));
    }

    void saysThatItCouldNotConnect() {
        AppForTests app;
        open(app);
        app.service.control(
            u"fail"_s,
            {{u"call"_s, u"ConnectTunnel"_s}, {u"code"_s, u"UNAVAILABLE"_s}, {u"times"_s, 99}});
        app.click(u"Connect to Germany"_s);
        waitForPage(app, Route::Main);
        // The app tries for ten seconds.
        QTRY_VERIFY_WITH_TIMEOUT(
            app.has(u"Krtek’s service does not answer. Mullvad may still be off."_s), 20'000);
    }

    void choosesAnEntryWithoutConnecting() {
        AppForTests app(u"multihop"_s);
        change(
            app,
            {{u"relay_settings"_s,
              QJsonObject{{u"normal"_s, QJsonObject{{u"wireguard_constraints"_s,
                                                     QJsonObject{{u"ip_version"_s, u"V4"_s}}}}}}}});
        QTRY_COMPARE(choice(app).ipVersion, relays::IpVersion::V4);
        const auto before = choice(app);
        open(app);
        QVERIFY(isMarked(app, u"Exit"_s) && !isMarked(app, u"Entry"_s));
        app.click(u"Entry"_s);
        QTRY_VERIFY(rows(app).contains(u">>de-ber-wg-001"_s));
        app.service.takeCalls();
        app.click(u"Connect to de-ber-wg-002"_s);
        // Goes on with the exit.
        QTRY_VERIFY(rows(app).contains(u">Gothenburg"_s));
        QCOMPARE(app.route(), Route::SelectLocation);
        auto expected = before;
        expected.entryLocation->hostname = u"de-ber-wg-002"_s;
        QTRY_COMPARE(choice(app), expected);
        QVERIFY(!app.service.takeCalls().contains(u"ConnectTunnel"_s));

        // The server of the entry can't be the exit as well.
        app.click(u"Expand Germany"_s);
        app.click(u"Expand Berlin"_s);
        app.waitFor(u"Connect to de-ber-wg-002 (Entry)"_s);
        QVERIFY(!app.isEnabled(u"Connect to de-ber-wg-002 (Entry)"_s));
        app.click(u"Connect to de-ber-wg-001"_s);
        waitForPage(app, Route::Main);
        QTRY_COMPARE(choice(app).location, berlin1);
    }

    void marksTheOnlyServerInTheListOfTheOtherHop() {
        AppForTests app(u"multihop"_s);
        auto &settings = app.session.mullvadSettings;
        const auto lists = [&app] { return app.session.service.settings().customLists; };
        auto berlin2 = berlin1;
        berlin2.hostname = u"de-ber-wg-002"_s;
        waitFor(settings.createList({.name = u"Mine"_s, .locations = {berlin2}}));
        QTRY_COMPARE(lists().size(), 1);
        const auto id = lists().first().id;
        waitFor(settings.changeRelays([id](RelayChoice newest) {
            newest.entryLocation = LocationId{.customList = id};
            return newest;
        }));
        open(app, {u"Germany"_s, u"Berlin"_s});
        app.waitFor(u"Connect to de-ber-wg-002 (Entry)"_s);
        QVERIFY(!app.isEnabled(u"Connect to de-ber-wg-002 (Entry)"_s));
        QVERIFY(app.isEnabled(u"Connect to de-ber-wg-001"_s));
        // Another server is in the list now.
        waitFor(settings.changeList(id, [](relays::CustomList newest) {
            newest.locations = {berlin1};
            return newest;
        }));
        app.waitFor(u"Connect to de-ber-wg-001 (Entry)"_s);
        QVERIFY(app.isEnabled(u"Connect to de-ber-wg-002"_s));
    }

    void swapsTheHopsFromTheMenu() {
        AppForTests app(u"multihop"_s);
        open(app);
        chooseInMenu(app, u"Open menu for Gothenburg"_s, u"Set as entry"_s);
        QTRY_COMPARE(choice(app).entryLocation, gothenburg);
        // A city has servers for both.
        QCOMPARE(choice(app).location, gothenburg);
        app.click(u"Entry"_s);
        QTRY_VERIFY(app.has(u"Open menu for Japan"_s));
        chooseInMenu(app, u"Open menu for Japan"_s, u"Set as exit"_s);
        QTRY_COMPARE(choice(app).location, LocationId{.country = u"jp"_s});
        QCOMPARE(app.route(), Route::SelectLocation);
        QVERIFY(!app.service.takeCalls().contains(u"ConnectTunnel"_s));
    }

    void offersOnlyPlacesThatCanBeTheOtherHop() {
        AppForTests app(u"multihop"_s);
        // Stockholm doesn't run, and Los Angeles has DAITA, which only the entry needs. Tokyo hasn't.
        waitFor(app.session.mullvadSettings.setDaita(true));
        open(app);
        const auto offers = [&app](const QString &place, const QString &option) {
            pressRow(app, u"Open menu for "_s + place);
            const auto last = u"Add %1 to new list"_s.arg(place);
            app.waitFor(last);
            const bool isThere = app.has(option);
            app.press(Qt::Key_Escape);
            [&] { QTRY_VERIFY(!app.has(last)); }();
            return isThere;
        };
        QTRY_VERIFY(offers(u"USA"_s, u"Set as entry"_s));
        QVERIFY(!offers(u"Japan"_s, u"Set as entry"_s));
        QVERIFY(!offers(u"Stockholm"_s, u"Set as entry"_s));
    }

    void showsTheLastPlacesOfEachHop() {
        AppForTests app(u"recents-and-lists"_s);
        open(app);
        // One of them doesn't exist any more.
        QTRY_COMPARE(rows(app).first(4),
                     (QStringList{u"Recents"_s, u"Berlin"_s, u"Nordic"_s, u"Custom lists"_s}));
        QCOMPARE(app.description(u"Connect to Berlin"_s), u"Germany"_s);
        // They have the same menus as below.
        app.click(u"Open menu for Berlin"_s);
        app.waitFor(u"Add Berlin to Nordic"_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Add Berlin to Nordic"_s));
        app.click(u"Open menu for Nordic"_s);
        app.waitFor(u"Edit name"_s);
        QVERIFY(app.has(u"Delete"_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Edit name"_s));
        chooseMultihop(app);
        app.waitFor(u"Entry"_s);
        app.click(u"Entry"_s);
        QTRY_COMPARE(rows(app).first(3),
                     (QStringList{u"Recents"_s, u"Japan"_s, u"Custom lists"_s}));
    }

    void switchesTheLastPlacesOffAndOn() {
        AppForTests app(u"recents-and-lists"_s);
        open(app);
        chooseInMenu(app, u"Open select location menu"_s, u"Disable recents"_s);
        app.waitFor(u"Disabling recents will also clear history."_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Disable"_s));
        QCOMPARE(app.route(), Route::SelectLocation);
        QCOMPARE(app.focusName(), u"Open select location menu"_s);
        QTRY_COMPARE(rows(app).first(), u"Recents"_s);

        chooseInMenu(app, u"Open select location menu"_s, u"Disable recents"_s);
        app.waitFor(u"Disable"_s);
        app.click(u"Disable"_s);
        QTRY_COMPARE(rows(app).first(), u"Custom lists"_s);
        QTRY_VERIFY(!app.has(u"Disable"_s));
        chooseInMenu(app, u"Open select location menu"_s, u"Enable recents"_s);
        QTRY_COMPARE(rows(app).first(2),
                     (QStringList{u"Recents"_s, u"No recent selection history"_s}));
    }

    void makesLists() {
        AppForTests app;
        open(app);
        app.click(u"Add a new custom list"_s);
        app.waitFor(u"Enter a name for the list"_s);
        QCOMPARE(app.focusName(), u"Create list"_s);
        QVERIFY(!app.isEnabled(u"Create"_s));
        app.type(u" Meadow "_s);
        QVERIFY(app.isEnabled(u"Create"_s));
        app.press(Qt::Key_Return);
        QTRY_VERIFY(rows(app).contains(u"Meadow"_s));
        QTRY_VERIFY(!app.has(u"Create"_s));
        QCOMPARE(app.focusName(), u"Add a new custom list"_s);
        QVERIFY(!app.isEnabled(u"Connect to Meadow"_s));

        // With a place at once, and a name that is there already.
        chooseInMenu(app, u"Open menu for Germany"_s, u"Add Germany to new list"_s);
        app.waitFor(u"Create"_s);
        app.type(u"Meadow"_s);
        app.press(Qt::Key_Return);
        app.waitFor(u"List names must be unique"_s);
        QVERIFY(!app.isEnabled(u"Create"_s));
        app.type(u"2"_s);
        // Another app was faster.
        app.service.failNext(u"CreateCustomList"_s, u"ALREADY_EXISTS"_s);
        app.click(u"Create"_s);
        QTRY_VERIFY(
            app.control(u"Create list"_s, QAccessible::EditableText)->property("invalid").toBool());
        QVERIFY(!app.isEnabled(u"Create"_s));
        app.click(u"Create list"_s, QAccessible::EditableText);
        app.press(Qt::Key_End);
        app.type(u"3"_s);
        // Any other failure can be over the next time.
        app.service.failNext(u"CreateCustomList"_s, u"INTERNAL"_s);
        app.click(u"Create"_s);
        QTRY_VERIFY(
            app.control(u"Create list"_s, QAccessible::EditableText)->property("invalid").toBool());
        QTRY_VERIFY(app.isEnabled(u"Create"_s));
        app.click(u"Create"_s);
        QTRY_VERIFY(rows(app).contains(u"Meadow23"_s));
        QCOMPARE(app.session.service.settings().customLists.last().locations,
                 QList<LocationId>{germany});
        QCOMPARE(app.session.service.settings().customLists.first().name, u"Meadow"_s);
    }

    void changesLists() {
        AppForTests app(u"custom-lists"_s);
        const auto lists = [&app] { return app.session.service.settings().customLists; };
        open(app);
        chooseInMenu(app, u"Open menu for Germany"_s, u"Add Germany to Empty"_s);
        QTRY_COMPARE(lists().last().locations, QList<LocationId>{germany});
        QTRY_VERIFY(app.isEnabled(u"Connect to Empty"_s));
        app.click(u"Open menu for Germany"_s);
        app.waitFor(u"Add Germany to Empty"_s);
        QVERIFY(!app.isEnabled(u"Add Germany to Empty"_s));
        QVERIFY(app.isEnabled(u"Add Germany to Nordic"_s));
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(u"Add Germany to Empty"_s));

        chooseInMenu(app, u"Open menu for Empty"_s, u"Edit name"_s);
        app.waitFor(u"Enter a new name for the list"_s);
        QVERIFY(!app.isEnabled(u"Save"_s));
        app.type(u" now"_s);
        app.press(Qt::Key_Return);
        QTRY_COMPARE(lists().last().name, u"Empty now"_s);
        QCOMPARE(lists().last().locations, QList<LocationId>{germany});

        // Nothing can be typed that would be lost when the dialog closes.
        chooseInMenu(app, u"Open menu for Empty now"_s, u"Edit name"_s);
        app.waitFor(u"Enter a new name for the list"_s);
        app.service.takeCalls();
        app.service.holdNext(u"UpdateCustomList"_s);
        app.press(Qt::Key_Backspace);
        app.press(Qt::Key_Return);
        waitForCall(app.service, u"UpdateCustomList"_s);
        app.type(u"adays"_s);
        QCOMPARE(app.control(u"Edit list name"_s, QAccessible::EditableText)
                     ->property("text")
                     .toString(),
                 u"Empty no"_s);
        app.service.release(u"UpdateCustomList"_s);
        QTRY_COMPARE(lists().last().name, u"Empty no"_s);
        QTRY_VERIFY(!app.has(u"Save"_s));
        app.click(u"Expand Empty no"_s);
        QTRY_VERIFY(rows(app).contains(u">Germany"_s));
        // The whole list, and a place in it without the list.
        app.click(u"Connect to Empty no"_s);
        QTRY_COMPARE(choice(app).location, LocationId{.customList = lists().last().id});
        waitForPage(app, Route::Main);
        open(app);
        app.click(u"Expand Nordic"_s);
        app.click(app.control(u"Connect to Gothenburg"_s));
        QTRY_COMPARE(choice(app).location, gothenburg);
    }

    void dimsAPlaceUntilItIsOutOfTheList() {
        AppForTests app(u"custom-lists"_s);
        open(app, {u"Nordic"_s});
        const auto places = rows(app);
        app.service.failNext(u"UpdateCustomList"_s, u"INTERNAL"_s);
        chooseInMenu(app, u"Open menu for Gothenburg"_s, u"Remove from list"_s);
        // It stays, and can be used again.
        waitForCall(app.service, u"UpdateCustomList"_s);
        QTRY_VERIFY(app.isEnabled(u"Connect to Gothenburg"_s));
        QTRY_COMPARE(rows(app), places);

        app.service.holdNext(u"UpdateCustomList"_s);
        const qreal below = topOf(app, u"Connect to Malmo"_s);
        chooseInMenu(app, u"Open menu for Gothenburg"_s, u"Remove from list"_s);
        QTRY_VERIFY(!app.isEnabled(u"Connect to Gothenburg"_s));
        QVERIFY(!app.isEnabled(u"Open menu for Gothenburg"_s));
        QCOMPARE(topOf(app, u"Connect to Malmo"_s), below);
        app.release(u"UpdateCustomList"_s);
        QTRY_VERIFY(!rows(app).contains(u">Gothenburg"_s));
        // The focus is on the row that took its place.
        QTRY_COMPARE(app.focusName(), u"Connect to Malmo"_s);
    }

    void asksBeforeAListIsDeleted() {
        AppForTests app(u"custom-lists"_s);
        open(app);
        const auto question = u"Do you want to delete the list Nordic?"_s;
        chooseInMenu(app, u"Open menu for Nordic"_s, u"Delete"_s);
        app.waitFor(question);
        QCOMPARE(app.focusName(), u"Cancel"_s);
        app.press(Qt::Key_Escape);
        QTRY_VERIFY(!app.has(question));
        QCOMPARE(app.focusName(), u"Open menu for Nordic"_s);
        QVERIFY(rows(app).contains(u"Nordic"_s));
        chooseInMenu(app, u"Open menu for Nordic"_s, u"Delete"_s);
        app.waitFor(question);
        app.click(u"Delete list"_s);
        QTRY_VERIFY(!rows(app).contains(u"Nordic"_s));
        QCOMPARE(app.session.service.settings().customLists.size(), 1);
    }

    void searches() {
        AppForTests app(u"custom-lists"_s);
        open(app);
        const auto all = rows(app);
        const qreal field = topOf(app, u"Search locations or servers"_s);
        app.type(u"got"_s);
        QTRY_COMPARE(rows(app).mid(3, 6),
                     (QStringList{u">>se-got-wg-001"_s, u">>se-got-wg-002"_s, u">>se-got-wg-003"_s,
                                  u">Click “...“ on a location to add it to a list"_s,
                                  u"All locations"_s, u"Sweden"_s}));
        QVERIFY(app.has(u"Showing 3 of 14"_s));
        // Without the search the countries are folded again. The list stays open, as in the old app.
        for (int i = 0; i < 3; ++i)
            app.press(Qt::Key_Backspace);
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
        QVERIFY(!app.has(u"Showing 3 of 14"_s) && app.has(u"Collapse Nordic"_s));
        app.click(u"Collapse Nordic"_s);
        QTRY_COMPARE(rows(app), all);
        app.click(u"Search locations or servers"_s);
        // One letter is not enough.
        app.type(u"q"_s);
        QTest::qWait(300);
        QTRY_COMPARE(rows(app), all);
        app.type(u"x"_s);
        app.waitFor(u"No result for qx."_s);
        QVERIFY(app.has(u"Try a different search."_s));
        QCOMPARE(topOf(app, u"Search locations or servers"_s), field);
        app.click(u"Clear"_s);
        QTRY_COMPARE(rows(app), all);
        QCOMPARE(app.focusName(), u"Search locations or servers"_s);
        // A list by its own name is complete, and can be chosen.
        app.type(u"nordi"_s);
        QTRY_COMPARE(rows(app).size(), 3);
        QVERIFY(app.isEnabled(u"Connect to Nordic"_s));
        // What was typed is gone when the user comes back.
        openFilter(app);
        goBack(app, Route::SelectLocation);
        QTRY_COMPARE(rows(app), all);
    }

    void filtersByOwnerAndProvider() {
        AppForTests app;
        const auto before = choice(app);
        open(app);
        openFilter(app);
        QCOMPARE(app.focusName(), u"Filter"_s);
        QVERIFY(app.isChecked(u"All providers"_s) && app.isChecked(u"xtom"_s));
        app.click(u"All providers"_s);
        QVERIFY(!app.isChecked(u"All providers"_s) && !app.isChecked(u"xtom"_s));
        QVERIFY(!app.isEnabled(u"No matching servers found"_s));
        app.click(u"All providers"_s);
        QVERIFY(app.isChecked(u"xtom"_s) && app.isEnabled(u"Apply"_s));
        app.click(u"All providers"_s);
        pressRow(app, u"DataPacket"_s);
        // Without Apply nothing is saved.
        goBack(app, Route::SelectLocation);
        QCOMPARE(choice(app), before);

        openFilter(app);
        QVERIFY(app.isChecked(u"All providers"_s));
        app.click(u"Rented only"_s);
        QVERIFY(!app.has(u"31173"_s));
        app.click(u"All providers"_s);
        pressRow(app, u"DataPacket"_s);
        app.click(u"Apply"_s);
        waitForPage(app, Route::SelectLocation);
        auto expected = before;
        expected.providers = {u"DataPacket"_s};
        expected.ownership = relays::Ownership::Rented;
        // The page closes before the service has answered.
        QTRY_COMPARE(choice(app), expected);
        QStringList chips;
        for (const auto *chip : app.items(u"Chip"_s))
            chips << chip->property("text").toString();
        QCOMPARE(chips, (QStringList{u"Rented"_s, u"Providers: 1"_s}));
        QTRY_VERIFY(!rows(app).contains(u"Japan"_s));
        QVERIFY(app.has(u"Showing 3 of 14"_s));

        // Each filter goes with its cross.
        app.click(u"Providers: 1"_s);
        QTRY_COMPARE(choice(app).providers, QStringList());
        QTRY_VERIFY(!app.has(u"Providers: 1"_s));
        app.click(u"Rented"_s);
        QTRY_COMPARE(choice(app), before);
        QTRY_VERIFY(!app.has(u"Filtered:"_s));
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
    }

    void goesBackOnlyOnceAfterAFilterIsApplied() {
        AppForTests app;
        open(app);
        openFilter(app);
        // One that lives longer than its page, as while the page slides away.
        app::FilterController filter(app.session, app.session.navigation.current());
        filter.setOwnership(int(relays::Ownership::Rented));
        app.service.holdNext(u"SetRelaySettings"_s);
        filter.apply();
        waitForCall(app.service, u"SetRelaySettings"_s);
        goBack(app, Route::SelectLocation);
        app.service.release(u"SetRelaySettings"_s);
        QTRY_COMPARE(choice(app).ownership, relays::Ownership::Rented);
        // The next change waits for the end of this one.
        waitFor(app.session.mullvadSettings.setMtu(0));
        QCOMPARE(app.route(), Route::SelectLocation);
    }

    void showsTheFiltersThatTheServiceUsesForTheEntry() {
        AppForTests app(u"multihop"_s);
        change(app, {{u"relay_settings"_s,
                      QJsonObject{{u"normal"_s,
                                   QJsonObject{{u"providers"_s, QJsonArray{u"31173"_s}},
                                               {u"wireguard_constraints"_s,
                                                QJsonObject{{u"entry_providers"_s,
                                                             QJsonArray{u"DataPacket"_s}}}}}}}}});
        QTRY_COMPARE(choice(app).entryProviders, QStringList{u"DataPacket"_s});
        const auto stored = choice(app);
        open(app);
        QTRY_VERIFY(!rows(app).contains(u"USA"_s));
        app.click(u"Entry"_s);
        QTRY_VERIFY(rows(app).contains(u"USA"_s));
        app.waitFor(u"Showing 3 of 14"_s);
        QVERIFY(app.has(u"Filtered:"_s));
        QCOMPARE(choice(app), stored);
        // The cross is for the filter that is shown.
        app.click(u"Providers: 1"_s);
        auto expected = stored;
        expected.entryProviders.clear();
        QTRY_COMPARE(choice(app), expected);
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
        app.click(u"Exit"_s);
        QTRY_VERIFY(!rows(app).contains(u"Japan"_s));
    }

    void showsOnlyServersThatCanDoIt_data() {
        QTest::addColumn<QString>("mode");
        QTest::addColumn<QString>("chip");
        QTest::addColumn<QStringList>("expected");
        QTest::newRow("QUIC") << u"QUIC"_s << u"Obfuscation: QUIC"_s
                              << QStringList{u"Germany"_s, u">Frankfurt"_s, u"Sweden"_s,
                                             u">Gothenburg"_s};
        QTest::newRow("LWO") << u"LWO"_s << u"Obfuscation: LWO"_s
                             << QStringList{u"Germany"_s, u">Frankfurt"_s, u"Sweden"_s,
                                            u">Gothenburg"_s, u">Malmo"_s};
    }

    void showsOnlyServersThatCanDoIt() {
        QFETCH(QString, mode);
        QFETCH(QString, chip);
        QFETCH(QStringList, expected);
        AppForTests app;
        open(app);
        chooseInMenu(app, u"Open select location menu"_s, u"Never"_s);
        QTRY_COMPARE(choice(app).multihop, Multihop::Never);
        change(app, {{u"obfuscation_settings"_s, QJsonObject{{u"selected_obfuscation"_s, mode}}}});
        app.waitFor(chip);
        QTRY_VERIFY(!rows(app).contains(u"Japan"_s));
        app.click(u"Expand Germany"_s);
        app.click(u"Expand Sweden"_s);
        QTRY_COMPARE(rows(app).mid(5), expected);
    }

    void aModeForOneServerShowsTheExit() {
        AppForTests app(u"multihop"_s);
        open(app);
        for (const auto &mode : {u"Never"_s, u"When needed"_s}) {
            app.click(u"Entry"_s);
            chooseInMenu(app, u"Open select location menu"_s, mode);
            QTRY_VERIFY(!app.has(u"Entry"_s));
            QCOMPARE(app.session.locationChoice.hop(), Hop::Exit);
            chooseInMenu(app, u"Open select location menu"_s, u"Always"_s);
            app.waitFor(u"Entry"_s);
            QVERIFY(isMarked(app, u"Exit"_s));
        }
        // It is remembered while the app runs, and the settings have the same effect.
        app.click(u"Entry"_s);
        goBack(app, Route::Main);
        openLocations(app);
        QVERIFY(isMarked(app, u"Entry"_s));
        openSettings(app);
        openRow(app, u"Multihop"_s, Route::MultihopSettings);
        pressRow(app, u"Always"_s);
        QCOMPARE(app.session.locationChoice.hop(), Hop::Exit);
    }

    void startsAtTheChosenServerThatComesLate() {
        // More often than the app asks before the page opens.
        AppForTests app({.scene = u"many-servers"_s, .prepareService = [](FakeService &service) {
                             service.holdNext(u"PartitionRelays"_s, 20);
                         }});
        openLocations(app);
        QCOMPARE(rows(app).last(), u"All locations"_s);
        app.service.release(u"PartitionRelays"_s);
        app.waitFor(u"Connect to c30-t2-wg-003"_s);
        checkThatTheChosenServerIsInTheMiddle(app);
    }

    void startsAtTheChosenServer() {
        AppForTests app(u"many-servers"_s);
        open(app);
        checkThatTheChosenServerIsInTheMiddle(app);
        // A screen reader hears which one it is.
        QVERIFY(isMarked(app, u"Connect to c30-t2-wg-003"_s));
        QVERIFY(!isMarked(app, u"Connect to c30-t2-wg-002"_s));
        QCOMPARE(app.focusName(), u"Search locations or servers"_s);
        // Only what can be seen, and a bit more.
        QVERIFY2(rows(app).size() < 30, qPrintable(QString::number(rows(app).size())));
    }

    void keepsTheRowsWhereTheyWere() {
        AppForTests app(u"many-servers"_s);
        chooseMultihop(app);
        open(app);
        const auto place = [&app] { return topOf(app, u"Connect to c30-t2-wg-003"_s); };
        const qreal chosen = place();
        view(app)->setProperty("contentY", view(app)->property("contentY").toReal() + 37);
        const qreal scrolled = place();
        QCOMPARE(scrolled, chosen - 37);
        // The other hop has a place of its own, and the way back leads here.
        app.click(u"Entry"_s);
        QTRY_VERIFY(app.has(u"Custom lists"_s));
        app.click(u"Exit"_s);
        QTRY_VERIFY(app.has(u"Connect to c30-t2-wg-003"_s));
        QCOMPARE(place(), scrolled);
        openFilter(app);
        goBack(app, Route::SelectLocation);
        QCOMPARE(place(), scrolled);
        // An event about something else changes nothing.
        change(app, {{u"allow_lan"_s, true}});
        QTRY_VERIFY(app.session.service.settings().allowLan);
        QCOMPARE(place(), scrolled);
        // A search starts at the beginning.
        app.click(u"Search locations or servers"_s);
        app.type(u"country"_s);
        QTRY_COMPARE(rows(app).first(), u"All locations"_s);
    }

    void unfoldsWithTheKeyboard() {
        AppForTests app(u"many-servers"_s);
        open(app);
        app.type(u"country 07"_s);
        QTRY_COMPARE(rows(app), (QStringList{u"All locations"_s, u"Country 07"_s}));
        QStringList way;
        for (int i = 0; i < 4; ++i) {
            app.press(Qt::Key_Tab);
            way << app.focusName();
        }
        QCOMPARE(way, (QStringList{u"Clear"_s, u"Connect to Country 07"_s,
                                   u"Open menu for Country 07"_s, u"Expand Country 07"_s}));
        app.press(Qt::Key_Return);
        QTRY_COMPARE(rows(app).size(), 5);
        // The button is the same one, and the rows it has unfolded come next.
        QCOMPARE(app.focusName(), u"Collapse Country 07"_s);
        way.clear();
        for (int i = 0; i < 7; ++i) {
            app.press(Qt::Key_Tab);
            way << app.focusName();
        }
        QCOMPARE(way.first(), u"Connect to Town 07-1"_s);
        QCOMPARE(way.last(), u"Connect to Town 07-3"_s);
        app.press(Qt::Key_Return);
        waitForPage(app, Route::Main);
        QTRY_COMPARE(choice(app).location, (LocationId{.country = u"c07"_s, .city = u"t3"_s}));
    }

    // The rows come from under their place, with no gap to what is below them at any moment.
    void placesUnfoldBitByBit() {
        AppForTests app(u"many-servers"_s);
        open(app);
        app.type(u"country 07"_s);
        QTRY_COMPARE(rows(app), (QStringList{u"All locations"_s, u"Country 07"_s}));
        const auto closed = app.items(u"LocationRow"_s).last()->height();
        app.mainWindow.setReducedMotion(false);
        for (const auto &[button, end] :
             {std::pair(u"Expand Country 07"_s, 5), std::pair(u"Collapse Country 07"_s, 2)}) {
            app.click(button);
            QList<qreal> heights;
            while (heights.size() < 2 || heights.last() != heights[heights.size() - 2] ||
                   rows(app).size() != end) {
                app.window.grabWindow();
                auto found = app.items(u"LocationRow"_s);
                std::ranges::sort(found, {},
                                  [](const auto *row) { return row->property("index").toInt(); });
                qreal below = found.first()->y();
                for (const auto *row : std::as_const(found)) {
                    QCOMPARE(row->y(), below);
                    below += row->height();
                    // Of the last one only a part is there.
                    if (const qreal part = row->property("shownPart").toReal(); part < 1)
                        QVERIFY(row->height() <= closed * part + 1);
                    const bool isInside = row->property("level").toInt() > 0;
                    QVERIFY(row->opacity() == 1 || isInside);
                }
                heights << below - found.first()->y();
                QTest::qWait(5);
            }
            // Neither all at once, nor there and back.
            QVERIFY(std::ranges::any_of(heights, [&](qreal height) {
                return height != heights.first() && height != heights.last();
            }));
            QVERIFY(end > 2 ? std::ranges::is_sorted(heights)
                            : std::ranges::is_sorted(heights, std::greater()));
        }
        QCOMPARE(app.items(u"LocationRow"_s).last()->height(), closed);
    }

    // Whatever comes meanwhile is shown at once, and nothing is left half open.
    void newsEndTheUnfolding() {
        AppForTests app;
        open(app);
        app.mainWindow.setReducedMotion(false);
        app.click(u"Expand Sweden"_s);
        app.click(u"Expand Germany"_s);
        // The one before is open at once, and not only when the list is drawn again without it.
        QTRY_VERIFY(rows(app).contains(u">Gothenburg"_s));
        change(app, {{u"allow_lan"_s, true}});
        QTRY_VERIFY(app.session.service.settings().allowLan);
        QVERIFY(rows(app).contains(u">Berlin"_s));
        for (const auto *row : app.items(u"LocationRow"_s)) {
            QCOMPARE(row->property("shownPart").toReal(), 1.0);
            QCOMPARE(row->opacity(), 1.0);
        }
    }

    void theKeyboardGoesThroughALongList() {
        AppForTests app(u"many-servers"_s);
        openLocations(app);
        QTRY_VERIFY(app.has(u"Connect to c30-t2-wg-003"_s));
        view(app)->setProperty("contentY", view(app)->property("originY"));
        app.control(u"Add a new custom list"_s)->forceActiveFocus(Qt::TabFocusReason);
        QStringList countries;
        for (int i = 0;
             i < 200 && countries.value(countries.size() - 1) != u"Connect to Country 50"; ++i) {
            app.press(Qt::Key_Tab);
            app.window.grabWindow();
            const auto name = app.focusName();
            if (name.startsWith(u"Connect to Country"))
                countries << name;
            // Always in view.
            const auto *item = app.window.activeFocusItem();
            const qreal top = item->mapToItem(view(app), QPointF()).y();
            QVERIFY2(top >= 0 && top + item->height() <= view(app)->height(), qPrintable(name));
        }
        QStringList expected;
        for (int i = 1; i <= 50; ++i)
            expected << u"Connect to Country %1"_s.arg(i, 2, 10, QChar(u'0'));
        QCOMPARE(countries, expected);
        // And back again, over rows that were not there meanwhile.
        for (int i = 0; i < 40; ++i) {
            app.press(Qt::Key_Backtab);
            app.window.grabWindow();
        }
        QCOMPARE(app.focusName(), u"Expand Country 36"_s);
        // Scrolled away with the mouse, it keeps the focus.
        view(app)->setProperty("contentY", view(app)->property("originY"));
        app.window.grabWindow();
        QCOMPARE(app.focusName(), u"Expand Country 36"_s);
        app.press(Qt::Key_Tab);
        app.window.grabWindow();
        QCOMPARE(app.focusName(), u"Connect to Country 37"_s);
    }

    void nothingMoves() {
        for (const QSize size : {QSize(800, 640), QSize(640, 480)}) {
            AppForTests app(u"custom-lists"_s);
            app.resize(size);
            open(app);
            const auto places = [&app] {
                return placesOf(app, u"LocationRow"_s) + placesOf(app, u"SearchField"_s) +
                       placesOf(app, u"TitleBar"_s);
            };
            const auto before = places();
            app.click(u"Open menu for Nordic"_s);
            app.waitFor(u"Edit name"_s);
            QCOMPARE(places(), before);
            app.click(u"Edit name"_s);
            app.waitFor(u"Enter a new name for the list"_s);
            const auto *dialog = app.control(u"Save"_s);
            const auto button = dialog->mapToScene(QPointF());
            for (int i = 0; i < 6; ++i)
                app.press(Qt::Key_Backspace);
            app.type(u"Empty"_s);
            app.waitFor(u"List names must be unique"_s);
            QCOMPARE(dialog->mapToScene(QPointF()), button);
            app.press(Qt::Key_Escape);
            QTRY_VERIFY(!app.has(u"Save"_s));
            // Another place is chosen by another app, and the connection comes up.
            change(app,
                   {{u"relay_settings"_s,
                     QJsonObject{
                         {u"normal"_s,
                          QJsonObject{{u"location"_s,
                                       QJsonObject{{u"location"_s,
                                                    QJsonObject{{u"country"_s, u"us"_s}}}}}}}}}});
            QTRY_COMPARE(choice(app).location, LocationId{.country = u"us"_s});
            app.session.connection.connectTunnel();
            QTRY_COMPARE(app.session.connection.state().phase, tunnel::Phase::Connected);
            QTest::qWait(50);
            QCOMPARE(places(), before);
        }
    }

    void waitsForTheLastAnswer() {
        AppForTests app;
        open(app);
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
        app.service.takeCalls();
        // The answer about Mullvad's own servers comes after the one about all of them.
        const auto setOwnership = [&app](relays::Ownership ownership) {
            waitFor(app.session.mullvadSettings.changeRelays([ownership](RelayChoice newest) {
                newest.ownership = ownership;
                return newest;
            }));
        };
        app.service.holdNext(u"PartitionRelays"_s);
        setOwnership(relays::Ownership::MullvadOwned);
        waitForCall(app.service, u"PartitionRelays"_s);
        setOwnership(relays::Ownership::Any);
        waitForCall(app.service, u"PartitionRelays"_s);
        app.service.release(u"PartitionRelays"_s);
        waitFor(app.session.client.getSettings());
        QTest::qWait(200);
        QVERIFY(rows(app).contains(u"Japan"_s));
        // Alone, that answer counts.
        setOwnership(relays::Ownership::MullvadOwned);
        QTRY_VERIFY(!rows(app).contains(u"Japan"_s));
        setOwnership(relays::Ownership::Any);
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
        // The same question isn't asked twice, but a new list of servers asks again.
        app.service.takeCalls();
        change(app, {{u"allow_lan"_s, true}});
        QTRY_VERIFY(app.session.service.settings().allowLan);
        QVERIFY(!app.service.takeCalls().contains(u"PartitionRelays"_s));
        app.service.control(u"event"_s,
                            {{u"value"_s, QJsonObject{{u"relay_list"_s, QJsonObject{}}}}});
        waitForCall(app.service, u"PartitionRelays"_s);
        QTRY_VERIFY(!rows(app).contains(u"Japan"_s));
    }

    void asksAgainAfterAFailure() {
        AppForTests app;
        open(app);
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
        const auto setOwnership = [&app](relays::Ownership ownership) {
            waitFor(app.session.mullvadSettings.changeRelays([ownership](RelayChoice newest) {
                newest.ownership = ownership;
                return newest;
            }));
        };
        app.service.takeCalls();
        for (int i = 0; i < 2; ++i)
            app.service.failNext(u"PartitionRelays"_s, u"INTERNAL"_s);
        setOwnership(relays::Ownership::MullvadOwned);
        QTRY_VERIFY(!rows(app).contains(u"Japan"_s));
        QCOMPARE(app.service.takeCalls().count(u"PartitionRelays"_s), 3);

        // Nobody looks at them on another page. The next visit asks at once.
        goBack(app, Route::Main);
        app.service.failNext(u"PartitionRelays"_s, u"INTERNAL"_s);
        setOwnership(relays::Ownership::Any);
        waitForCall(app.service, u"PartitionRelays"_s);
        QTest::qWait(800);
        QVERIFY(!app.service.takeCalls().contains(u"PartitionRelays"_s));
        openLocations(app);
        QTRY_VERIFY(rows(app).contains(u"Japan"_s));
        QCOMPARE(app.service.takeCalls().count(u"PartitionRelays"_s), 1);
    }

private:
    static void checkThatTheChosenServerIsInTheMiddle(AppForTests &app) {
        const auto *chosen = app.control(u"Connect to c30-t2-wg-003"_s);
        const auto *list = view(app);
        const qreal middle = chosen->mapToItem(list, QPointF(0, chosen->height() / 2)).y();
        QVERIFY2(qAbs(middle - list->height() / 2) < 30, qPrintable(QString::number(middle)));
    }

    static void chooseMultihop(AppForTests &app) {
        change(app, {{u"relay_settings"_s,
                      QJsonObject{{u"normal"_s,
                                   QJsonObject{{u"wireguard_constraints"_s,
                                                QJsonObject{{u"multihop"_s, u"Always"_s}}}}}}}});
        QTRY_COMPARE(choice(app).multihop, Multihop::Always);
    }
};

QTEST_MAIN(SelectLocationTest)
#include "tst_select-location.moc"
