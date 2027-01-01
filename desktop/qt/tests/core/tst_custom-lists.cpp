// SPDX-License-Identifier: GPL-3.0-or-later
// Lists of places, and their names (F-136).
#include "locations/custom-lists.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::locations;

namespace {

const Catalog catalog;
const QList<relays::CustomList> lists{{.id = u"1"_s, .name = u"Nordic"_s},
                                      {.id = u"2"_s, .name = u"South"_s}};

} // namespace

class CustomListsTest : public QObject {
    Q_OBJECT

private slots:
    void addsAndRemovesPlaces() {
        const relays::LocationId city{.country = u"us"_s, .city = u"san"_s};
        const relays::LocationId sameCode{.country = u"cl"_s, .city = u"san"_s};
        relays::CustomList list{.id = u"1"_s, .name = u"A"_s, .locations = {city}};
        QCOMPARE(withPlaceAdded(list, city), list);
        const auto both = withPlaceAdded(list, sameCode);
        QCOMPARE(both.locations, (QList<relays::LocationId>{city, sameCode}));
        QCOMPARE(both.name, list.name);
        QCOMPARE(withPlaceRemoved(both, sameCode), list);
        QCOMPARE(findList(lists, u"2"_s)->name, u"South"_s);
        QCOMPARE(findList(lists, u"3"_s), nullptr);
    }

    void checksTheNameOfANewList() {
        ListName name;
        name.start({});
        // Nothing is wrong before something is typed.
        QVERIFY(!name.isWrong(lists) && !name.canSave(lists));
        QCOMPARE(name.hint(lists, catalog), u"Enter a name for the list"_s);
        name.type(u" North "_s);
        QVERIFY(name.canSave(lists));
        QCOMPARE(name.name(), u"North"_s);
        QCOMPARE(name.text(), u" North "_s);
        for (const auto &text : {u"Nordic"_s, u"  Nordic "_s}) {
            name.type(text);
            QVERIFY(name.isWrong(lists) && !name.canSave(lists));
            QCOMPARE(name.hint(lists, catalog), u"List names must be unique"_s);
        }
        for (const auto &text : {u""_s, u"  "_s}) {
            name.type(text);
            QVERIFY(name.isWrong(lists) && !name.canSave(lists));
            QCOMPARE(name.hint(lists, catalog), u"Enter a name for the list"_s);
        }
        // Upper and lower case are different names, as for the service.
        name.type(u"nordic"_s);
        QVERIFY(name.canSave(lists));
        name.refuse();
        QVERIFY(name.isWrong(lists) && !name.canSave(lists));
        name.type(u"nordic 2"_s);
        QVERIFY(name.canSave(lists));
        // Marked, but it can be tried again.
        name.fail();
        QVERIFY(name.isWrong(lists) && name.canSave(lists));
        name.type(u"nordic 3"_s);
        QVERIFY(!name.isWrong(lists));
    }

    void checksAnotherNameForAList() {
        ListName name;
        name.start(u"Nordic"_s);
        QVERIFY(!name.isNew() && !name.canSave(lists) && !name.isWrong(lists));
        QCOMPARE(name.hint(lists, catalog), u"Enter a new name for the list"_s);
        name.type(u"South"_s);
        QVERIFY(name.isWrong(lists));
        // Its own name is no change.
        for (const auto &same : {u"Nordic"_s, u" Nordic "_s}) {
            name.type(same);
            QVERIFY(!name.isWrong(lists) && !name.canSave(lists));
            QCOMPARE(name.hint(lists, catalog), u"Enter a new name for the list"_s);
        }
        name.type(u"North"_s);
        QVERIFY(name.canSave(lists));
        name.start(u"South"_s);
        QCOMPARE(name.text(), u"South"_s);
        QVERIFY(!name.canSave(lists));
    }
};

QTEST_GUILESS_MAIN(CustomListsTest)
#include "tst_custom-lists.moc"
