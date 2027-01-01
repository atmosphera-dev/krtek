// SPDX-License-Identifier: GPL-3.0-or-later
// The tree of places. The old app has no unit tests for it (renderer/features/locations/utils, F-93 to F-95,
// F-131, F-132, F-135).
#include "place-fixtures.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::locations;
using namespace krtek::locations::fixtures;
using settings::Multihop;
using settings::RelayChoice;

namespace {

const Catalog english;

QList<Place> countries(const Chosen &chosen = {}, const Catalog &catalog = english) {
    return countryPlaces(servers(), allServers(), chosen, catalog);
}

Place placeAt(const QList<Place> &places, const relays::LocationId &id) {
    const auto found = recentPlaces({id}, places, {});
    return found.value(0);
}

Chosen otherIs(const relays::LocationId &id) {
    return chosenPlaces(Hop::Exit, {.entryLocation = id, .multihop = Multihop::Always});
}

} // namespace

class PlacesTest : public QObject {
    Q_OBJECT

private slots:
    void sortsNamesAndNumbers() {
        const auto places = countries();
        QCOMPARE(names(places), (QStringList{u"Chile"_s, u"Sweden"_s, u"USA"_s}));
        QCOMPARE(names(places.at(1).places), (QStringList{u"Gothenburg"_s, u"Malmö"_s}));
        QCOMPARE(names(places.at(1).places.first().places),
                 (QStringList{u"se-got-wg-2"_s, u"se-got-wg-10"_s}));
    }

    void sortsInTheLanguageOfTheApp() {
        relays::RelayList list;
        for (const auto &[code, name] :
             {std::pair(u"at"_s, u"Austria"_s), std::pair(u"ch"_s, u"Switzerland"_s),
              std::pair(u"se"_s, u"Sweden"_s), std::pair(u"za"_s, u"South Africa"_s)})
            list.countries.append(
                {.name = name,
                 .code = code,
                 .cities = {{.name = name, .code = code, .relays = {server(code)}}}});
        const QSet<QString> listed{u"at"_s, u"ch"_s, u"se"_s, u"za"_s};
        Catalog catalog;
        catalog.setLanguage(u"de"_s);
        // Ö is sorted with O, and not behind Z.
        QCOMPARE(names(countryPlaces(list, listed, {}, catalog)),
                 (QStringList{u"Österreich"_s, u"Schweden"_s, u"Schweiz"_s, u"Südafrika"_s}));
        // In Swedish it comes last.
        catalog.setLanguage(u"sv"_s);
        QCOMPARE(names(countryPlaces(list, listed, {}, catalog)).last(), u"Österrike"_s);
    }

    void leavesOutWhatHasNoServer() {
        const auto places = countryPlaces(servers(), {u"se-got-wg-2"_s, u"gone"_s}, {}, english);
        QCOMPARE(names(places), QStringList{u"Sweden"_s});
        QCOMPARE(names(places.first().places), QStringList{u"Gothenburg"_s});
        QCOMPARE(serverCount(places), 1);
        QCOMPARE(serverCount(countries()), 5);
        QVERIFY(countryPlaces(servers(), {}, {}, english).isEmpty());
    }

    void unfoldsTheWayToTheChosenOne() {
        const auto withServer = countries({.own = server10});
        QVERIFY(withServer.at(1).isOpen && !withServer.at(1).isChosen);
        QVERIFY(withServer.at(1).places.first().isOpen);
        QVERIFY(withServer.at(1).places.first().places.last().isChosen);
        QVERIFY(!withServer.first().isOpen);
        const auto withCountry = countries({.own = sweden});
        QVERIFY(withCountry.at(1).isChosen && !withCountry.at(1).isOpen);
        // Only the one in its own country.
        const auto withCity = countries({.own = sanJose});
        QVERIFY(withCity.last().isOpen && withCity.last().places.first().isChosen);
        QVERIFY(!withCity.first().isOpen && !withCity.first().places.first().isChosen);
    }

    void turnsOffWhatDoesNotRun() {
        const auto places = countries();
        const auto off = placeAt(places, malmo);
        QCOMPARE(off.off, Off::Inactive);
        QCOMPARE(off.places.first().off, Off::Inactive);
        QCOMPARE(labelOf(off, english), u"Malmö"_s);
        QCOMPARE(places.at(1).off, Off::No);
    }

    void turnsOffTheServerOfTheOtherHop() {
        const auto places = countries(otherIs(server2));
        const auto server = placeAt(places, server2);
        QCOMPARE(server.off, Off::Entry);
        QCOMPARE(labelOf(server, english), u"se-got-wg-2 (Entry)"_s);
        QCOMPARE(placeAt(places, server10).off, Off::No);
        QCOMPARE(placeAt(places, gothenburg).off, Off::No);
        // Two servers are enough for both hops.
        for (const auto &id : {gothenburg, sweden})
            QCOMPARE(placeAt(countries(otherIs(id)), id).off, Off::No);
    }

    void turnsOffAPlaceWithOnlyOneServerLeft_data() {
        QTest::addColumn<relays::LocationId>("other");
        QTest::newRow("server") << relays::LocationId{
            .country = u"us"_s, .city = u"san"_s, .hostname = u"us-san-wg-001"_s};
        QTest::newRow("city") << sanJose;
        QTest::newRow("country") << relays::LocationId{.country = u"us"_s};
    }

    void turnsOffAPlaceWithOnlyOneServerLeft() {
        QFETCH(relays::LocationId, other);
        const auto places =
            countries(chosenPlaces(Hop::Entry, {.location = other, .multihop = Multihop::Always}));
        const auto &usa = places.last();
        if (other != relays::LocationId{.country = u"us"_s}) {
            QCOMPARE(usa.places.first().off, Off::Exit);
            QCOMPARE(usa.places.first().places.first().off, Off::Exit);
        }
        QCOMPARE(usa.off, Off::Exit);
        QCOMPARE(labelOf(usa.places.first(), english), u"San Jose, CA (Exit)"_s);
        // The city with the same code in another country stays.
        QCOMPARE(places.first().off, Off::No);
        QCOMPARE(places.first().places.first().off, Off::No);
    }

    void countsOnlyServersThatRun() {
        auto list = servers();
        list.countries[1].cities[1].relays[0].active = false;
        const auto places = countryPlaces(list, allServers(), otherIs(sweden), english);
        QCOMPARE(placeAt(places, sweden).off, Off::Entry);
        // For the same reason as the country, also the one that doesn't run.
        QCOMPARE(placeAt(places, malmo).off, Off::Entry);
    }

    void knowsTheOtherHop() {
        const RelayChoice choice{
            .location = sweden, .entryLocation = malmo, .multihop = Multihop::Always};
        const auto exit = chosenPlaces(Hop::Exit, choice);
        QCOMPARE(exit.own, sweden);
        QCOMPARE(exit.other, malmo);
        QCOMPARE(exit.otherReason, Off::Entry);
        const auto entry = chosenPlaces(Hop::Entry, choice);
        QCOMPARE(entry.own, malmo);
        QCOMPARE(entry.other, sweden);
        QCOMPARE(entry.otherReason, Off::Exit);
        auto other = choice;
        // The entry stays in the settings, but the service doesn't use it.
        for (const auto multihop : {Multihop::WhenNeeded, Multihop::Never}) {
            other.multihop = multihop;
            QCOMPARE(chosenPlaces(Hop::Exit, other).other, std::nullopt);
            QCOMPARE(chosenPlaces(Hop::Exit, other).otherReason, Off::No);
        }
        other = {.multihop = Multihop::Always};
        // The service can need the only server that fits, also when no place is chosen.
        QCOMPARE(chosenPlaces(Hop::Exit, other).other, std::nullopt);
        QCOMPARE(chosenPlaces(Hop::Exit, other).otherReason, Off::Entry);
    }

    void turnsOffWhatTheServiceNeedsForTheOtherHop() {
        // The entry is a list with Santiago in it.
        auto chosen = otherIs({.customList = u"1"_s});
        chosen.taken = {u"cl-san-wg-001"_s};
        const auto places = countries(chosen);
        QCOMPARE(places.first().off, Off::Entry);
        QCOMPARE(placeAt(places, santiago).off, Off::Entry);
        QCOMPARE(placeAt(places, sanJose).off, Off::No);
    }

    void takesListsWithPlacesThatAreGone() {
        const relays::LocationId gone{.country = u"no"_s, .city = u"osl"_s};
        const QList<relays::CustomList> lists{
            {.id = u"1"_s, .name = u"South"_s, .locations = {gone, santiago, server2}},
            {.id = u"2"_s, .name = u"Gone"_s, .locations = {gone}},
            {.id = u"3"_s, .name = u"Empty"_s}};
        const auto places = listPlaces(lists, countries(), {});
        QCOMPARE(names(places), (QStringList{u"South"_s, u"Gone"_s, u"Empty"_s}));
        // As the user has put them in. A city is the one in its own country.
        QCOMPARE(names(places.first().places), (QStringList{u"Santiago"_s, u"se-got-wg-2"_s}));
        QCOMPARE(places.first().off, Off::No);
        for (int i : {1, 2}) {
            QVERIFY(places.at(i).places.isEmpty());
            QCOMPARE(places.at(i).off, Off::Inactive);
        }
    }

    void choosesAndUnfoldsLists() {
        const QList<relays::CustomList> lists{
            {.id = u"1"_s, .name = u"A"_s, .locations = {gothenburg}},
            {.id = u"2"_s, .name = u"B"_s, .locations = {malmo}}};
        const Chosen list{.own = relays::LocationId{.customList = u"1"_s}};
        auto places = listPlaces(lists, countries(list), list);
        QVERIFY(places.first().isChosen && !places.first().isOpen && !places.last().isChosen);
        const Chosen server{.own = server2};
        places = listPlaces(lists, countries(server), server);
        QVERIFY(!places.first().isChosen && places.first().isOpen && !places.last().isOpen);
    }

    void turnsOffAListWhenTheOtherHopNeedsItsOnlyServer() {
        const relays::LocationId id{.customList = u"1"_s};
        const auto offWith = [&](const QList<relays::LocationId> &locations, const Chosen &chosen) {
            return listPlaces({{.id = u"1"_s, .name = u"A"_s, .locations = locations}},
                              countries(chosen), chosen)
                .first();
        };
        QCOMPARE(offWith({santiago}, otherIs(id)).off, Off::Entry);
        QCOMPARE(offWith({santiago, sanJose}, otherIs(id)).off, Off::No);
        // The same server twice is one server.
        const relays::LocationId server{
            .country = u"cl"_s, .city = u"san"_s, .hostname = u"cl-san-wg-001"_s};
        QCOMPARE(offWith({santiago, server}, otherIs(id)).off, Off::Entry);
        QCOMPARE(offWith({santiago}, otherIs(santiago)).off, Off::Entry);
        QCOMPARE(offWith({santiago, malmo}, otherIs(santiago)).off, Off::Entry);
        QCOMPARE(offWith({malmo}, otherIs(santiago)).off, Off::Inactive);
    }

    void findsPlaces() {
        const auto all = countries();
        QVERIFY(foundPlaces(all, u"nowhere"_s).isEmpty());
        // Only the servers that were found, with the way to them.
        auto found = foundPlaces(all, u"WG-10"_s);
        QCOMPARE(names(found), QStringList{u"Sweden"_s});
        QVERIFY(found.first().isOpen && found.first().places.first().isOpen);
        QCOMPARE(names(found.first().places.first().places), QStringList{u"se-got-wg-10"_s});
        // A city by its name has all its servers, and stays folded.
        found = foundPlaces(all, u"gothen"_s);
        QCOMPARE(names(found.first().places), QStringList{u"Gothenburg"_s});
        QVERIFY(found.first().isOpen && !found.first().places.first().isOpen);
        QCOMPARE(found.first().places.first().places.size(), 2);
        // And a country all its cities.
        found = foundPlaces(all, u"swe"_s);
        QCOMPARE(found.first().places.size(), 2);
        QVERIFY(!found.first().isOpen);
        QCOMPARE(names(foundPlaces(all, u"MALMÖ"_s).first().places), QStringList{u"Malmö"_s});
    }

    void findsLists() {
        const auto lists =
            listPlaces({{.id = u"1"_s, .name = u"Nordic"_s, .locations = {gothenburg, malmo}},
                        {.id = u"2"_s, .name = u"Empty"_s}},
                       countries(), {});
        auto found = foundPlaces(lists, u"malm"_s);
        QCOMPARE(names(found), QStringList{u"Nordic"_s});
        QVERIFY(found.first().isOpen);
        QCOMPARE(names(found.first().places), QStringList{u"Malmö"_s});
        // By its own name it is complete, and can be chosen. In the old app it was empty and off.
        found = foundPlaces(lists, u"nord"_s);
        QCOMPARE(found.first().places.size(), 2);
        QVERIFY(!found.first().isOpen);
        QCOMPARE(found.first().off, Off::No);
        QCOMPARE(names(foundPlaces(lists, u"empty"_s)), QStringList{u"Empty"_s});
    }

    void remembersTheLastPlaces() {
        const auto all = countries();
        const auto lists = listPlaces({{.id = u"1"_s, .name = u"Nordic"_s}}, all, {});
        const relays::LocationId gone{.country = u"no"_s};
        const relays::LocationId list{.customList = u"1"_s};
        const relays::LocationId goneList{.customList = u"2"_s};
        QCOMPARE(names(recentPlaces({gone, santiago, goneList, santiago, list, server2, sweden},
                                    all, lists)),
                 (QStringList{u"Santiago"_s, u"Nordic"_s, u"se-got-wg-2"_s}));
        QCOMPARE(names(recentPlaces({sanJose}, all, lists)), QStringList{u"San Jose, CA"_s});
        QVERIFY(recentPlaces({}, all, lists).isEmpty());
    }

    void namesWhatAPlaceIsIn() {
        Catalog catalog;
        catalog.setLanguage(u"de"_s);
        const auto all = countries({}, catalog);
        QCOMPARE(parentsText(placeAt(all, server2), all), u"Göteborg, Schweden"_s);
        QCOMPARE(parentsText(placeAt(all, sanJose), all), u"Vereinigte Staaten"_s);
        QCOMPARE(parentsText(placeAt(all, sweden), all), QString());
    }
};

QTEST_GUILESS_MAIN(PlacesTest)
#include "tst_places.moc"
