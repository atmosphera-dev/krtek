// SPDX-License-Identifier: GPL-3.0-or-later
// "Select location" as rows, and which of them are unfolded.
#include "locations/location-rows.h"
#include "locations/scroll-memory.h"
#include "place-fixtures.h"
#include "row-list.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::locations;
using namespace krtek::locations::fixtures;

namespace {

const Catalog catalog;
const QList<relays::CustomList> lists{
    {.id = u"1"_s, .name = u"Nordic"_s, .locations = {gothenburg, malmo}},
    {.id = u"2"_s, .name = u"Empty"_s}};

struct Page {
    explicit Page(const Chosen &chosen = {}) : chosen(chosen) { update(); }

    // As the page does it, when something has changed.
    void update(const QString &search = {}) {
        auto countries = countryPlaces(servers(), allServers(), chosen, catalog);
        auto lists = listPlaces(stored, countries, chosen);
        if (!search.isEmpty()) {
            countries = foundPlaces(countries, search);
            lists = foundPlaces(lists, search);
        }
        open.update(countries, lists, !search.isEmpty());
        listing.search = search;
        listing.lists = lists;
        listing.countries = countries;
        listing.allServers = 5;
    }

    LocationRows rows() const { return locationRows(listing, open, catalog); }

    // Each with its level.
    QStringList texts() const {
        QStringList texts;
        for (const auto &row : rows().rows)
            texts << QString(row.level, u'>') + row.text;
        return texts;
    }

    LocationRow row(const QString &text) const {
        for (const auto &row : rows().rows) {
            if (row.text == text)
                return row;
        }
        qFatal("There is no row %ls", qUtf16Printable(text));
    }

    void unfold(const QString &text, bool on = true) { open.set(row(text).key, on); }

    Chosen chosen;
    QList<relays::CustomList> stored = fixtures_lists();
    static QList<relays::CustomList> fixtures_lists() { return ::lists; }
    OpenPlaces open;
    Listing listing;
};

const auto listHint = u">Click “...“ on a location to add it to a list"_s;

} // namespace

class LocationRowsTest : public QObject {
    Q_OBJECT

private slots:
    void showsEverySection() {
        Page page;
        page.listing.recents = QList<Place>();
        QCOMPARE(page.texts(),
                 (QStringList{u"Recents"_s, u"No recent selection history"_s, u"Custom lists"_s,
                              u"Nordic"_s, u"Empty"_s, listHint, u"All locations"_s, u"Chile"_s,
                              u"Sweden"_s, u"USA"_s}));
        QVERIFY(page.row(u"Custom lists"_s).canAdd);
        QCOMPARE(page.row(u"All locations"_s).detail, QString());
        const auto empty = page.row(u"Empty"_s);
        QCOMPARE(empty.detail, u"Empty"_s);
        QVERIFY(!empty.isUsable && empty.unfolds && !empty.canUnfold);
        // Switched off.
        page.listing.recents.reset();
        QCOMPARE(page.texts().first(), u"Custom lists"_s);
        page.stored.clear();
        page.update();
        QCOMPARE(page.texts().at(1), u"Add a custom list by clicking the “+” icon"_s);
    }

    void keepsTheDistances() {
        Page page;
        page.listing.recents = QList<Place>();
        page.unfold(u"Nordic"_s);
        QList<int> gaps;
        for (const auto &row : page.rows().rows)
            gaps << row.gapAbove;
        // Recents, note, lists, Nordic, two in it, Empty, note, all, three countries.
        QCOMPARE(gaps, (QList<int>{0, 4, 24, 4, 1, 1, 4, 4, 24, 4, 4, 4}));
        page.stored = {{.id = u"1"_s, .name = u"Nordic"_s}};
        page.update();
        page.listing.recents = page.listing.countries.first(1);
        gaps.clear();
        for (const auto &row : page.rows().rows)
            gaps << row.gapAbove;
        QCOMPARE(gaps.first(3), (QList<int>{0, 4, 28}));
    }

    void unfoldsPlaces() {
        Page page;
        page.unfold(u"Sweden"_s);
        QCOMPARE(page.texts().mid(5),
                 (QStringList{u"Chile"_s, u"Sweden"_s, u">Gothenburg"_s, u">Malmö"_s, u"USA"_s}));
        page.unfold(u"Gothenburg"_s);
        QCOMPARE(page.texts().mid(7), (QStringList{u">Gothenburg"_s, u">>se-got-wg-2"_s,
                                                   u">>se-got-wg-10"_s, u">Malmö"_s, u"USA"_s}));
        const auto sweden = page.row(u"Sweden"_s);
        QVERIFY(sweden.isFirst && !sweden.isLast && sweden.isOpen);
        QCOMPARE(sweden.unfoldName, u"Collapse Sweden"_s);
        const auto malmo = page.row(u"Malmö"_s);
        QVERIFY(!malmo.isFirst && malmo.isLast && !malmo.isUsable && !malmo.canUnfold);
        QVERIFY(!page.row(u"se-got-wg-10"_s).isLast && !page.row(u"se-got-wg-10"_s).unfolds);
        const auto usa = page.row(u"USA"_s);
        QVERIFY(usa.isFirst && usa.isLast);
        page.unfold(u"Sweden"_s, false);
        QCOMPARE(page.texts().size(), 8);
        // Gothenburg is still unfolded in there.
        page.unfold(u"Sweden"_s);
        QVERIFY(page.texts().contains(u">>se-got-wg-2"_s));
    }

    void startsAtTheChosenPlace() {
        Page page({.own = server10});
        const auto rows = page.rows();
        QCOMPARE(rows.rows.at(rows.chosen).text, u"se-got-wg-10"_s);
        QVERIFY(rows.rows.at(rows.chosen).isChosen);
        // The user folds it, and that stays while nothing else is chosen.
        page.unfold(u"Sweden"_s, false);
        page.update();
        QVERIFY(!page.row(u"Sweden"_s).isOpen);
        QCOMPARE(page.rows().chosen, -1);
        page.chosen.own = fixtures::sanJose;
        page.update();
        QVERIFY(page.row(u"USA"_s).isOpen && !page.row(u"Sweden"_s).isOpen);
        page.chosen.own = server2;
        page.update();
        QVERIFY(page.row(u"Sweden"_s).isOpen && !page.row(u"USA"_s).isOpen);
        page.open.clear();
        page.chosen.own.reset();
        page.update();
        QVERIFY(!page.row(u"Sweden"_s).isOpen);
    }

    void givesEachPlaceItsMenu() {
        Page page;
        page.unfold(u"Nordic"_s);
        page.listing.recents = {page.listing.lists.first(), page.listing.countries.last()};
        const auto rows = page.rows().rows;
        QCOMPARE(rows.at(1).menu, RowMenu::ListMenu);
        QCOMPARE(rows.at(2).menu, RowMenu::PlaceMenu);
        QVERIFY(!rows.at(1).unfolds && !rows.at(2).unfolds && rows.at(2).isLast);
        QCOMPARE(rows.at(4).menu, RowMenu::ListMenu);
        QCOMPARE(rows.at(4).menuName, u"Open menu for Nordic"_s);
        QCOMPARE(rows.at(5).text, u"Gothenburg"_s);
        QCOMPARE(rows.at(5).menu, RowMenu::PlaceInListMenu);
        QCOMPARE(rows.at(5).chooseName, u"Connect to Gothenburg"_s);
        page.open.set(rows.at(5).key, true);
        QCOMPARE(page.rows().rows.at(6).text, u"se-got-wg-2"_s);
        QCOMPARE(page.rows().rows.at(6).menu, RowMenu::NoMenu);
        QCOMPARE(page.rows().rows.at(6).level, 2);
        // Every row has a key of its own, also for the same place in several sections.
        QSet<QString> keys;
        for (const auto &row : page.rows().rows)
            keys << row.key;
        QCOMPARE(keys.size(), page.rows().rows.size());
    }

    void givesAServerThatAListHasTwiceTwoRows() {
        Page page;
        page.stored = {{.id = u"1"_s, .name = u"Both"_s, .locations = {gothenburg, server2}}};
        page.update();
        RowsOf<LocationRow> model;
        const auto show = [&] {
            model.setRows(page.rows().rows);
            QStringList names;
            for (const auto &row : model.rows().mid(2, 4))
                names << QString(row.level, u'>') + row.text;
            return names;
        };
        page.unfold(u"Both"_s);
        const QStringList folded{u">Gothenburg"_s, u">se-got-wg-2"_s, listHint, u"All locations"_s};
        QCOMPARE(show(), folded);
        page.unfold(u"Gothenburg"_s);
        QCOMPARE(show(), (QStringList{u">Gothenburg"_s, u">>se-got-wg-2"_s, u">>se-got-wg-10"_s,
                                      u">se-got-wg-2"_s}));
        page.unfold(u"Gothenburg"_s, false);
        QCOMPARE(show(), folded);
        QCOMPARE(model.rows(), page.rows().rows);
    }

    void knowsWhatARowStandsFor() {
        Page page;
        page.unfold(u"Nordic"_s);
        const auto rows = page.rows();
        const auto target = rows.targets.value(page.row(u"Gothenburg"_s).key);
        // Without the list, as it is saved.
        QCOMPARE(target.place.id, gothenburg);
        QCOMPARE(target.list, u"1"_s);
        QCOMPARE(rows.targets.value(page.row(u"Sweden"_s).key).list, QString());
        QCOMPARE(rows.targets.value(page.row(u"Nordic"_s).key).place.id.customList, u"1"_s);
    }

    void namesWhatARecentPlaceIsIn() {
        Page page;
        page.listing.recents = recentPlaces({server2}, page.listing.countries, {});
        const auto row = page.rows().rows.at(1);
        QCOMPARE(row.text, u"se-got-wg-2"_s);
        QCOMPARE(row.detail, u"Gothenburg, Sweden"_s);
    }

    void dimsWhatIsAboutToGo() {
        Page page;
        page.unfold(u"Nordic"_s);
        page.unfold(u"Gothenburg"_s);
        page.listing.busy = {page.row(u"Gothenburg"_s).key};
        QVERIFY(page.row(u"Gothenburg"_s).isBusy && !page.row(u"Gothenburg"_s).isUsable);
        QVERIFY(!page.row(u"se-got-wg-2"_s).isUsable);
        QVERIFY(page.row(u"Nordic"_s).isUsable);
        QVERIFY(page.row(u"Sweden"_s).isUsable);
        page.listing.busy = {u"1"_s};
        for (const auto &name : {u"Nordic"_s, u"Gothenburg"_s})
            QVERIFY(!page.row(name).isUsable && !page.row(name).canUnfold);
        // Nothing can be saved.
        page.listing.busy.clear();
        page.listing.canChoose = false;
        QVERIFY(!page.row(u"Sweden"_s).isUsable && page.row(u"Sweden"_s).canUnfold);
    }

    void showsOnlyWhatIsFound() {
        Page page;
        page.listing.recents = QList<Place>();
        page.update(u"malm"_s);
        QCOMPARE(page.texts(), (QStringList{u"Custom lists"_s, u"Nordic"_s, u">Malmö"_s, listHint,
                                            u"All locations"_s, u"Sweden"_s, u">Malmö"_s}));
        QCOMPARE(page.row(u"All locations"_s).detail, u"Showing 1 of 5"_s);
        page.update(u"usa"_s);
        QCOMPARE(page.texts(), (QStringList{u"All locations"_s, u"USA"_s}));
        page.update(u"<b>x</b>"_s);
        const auto nothing = page.rows().rows;
        QCOMPARE(nothing.size(), 1);
        QCOMPARE(nothing.first().kind, RowKind::NothingFound);
        QCOMPARE(nothing.first().text, u"No result for <b>&lt;b&gt;x&lt;/b&gt;</b>."_s);
        // Without the search the countries are folded again.
        page.update();
        QVERIFY(!page.row(u"Sweden"_s).isOpen);
        QVERIFY(page.row(u"Chile"_s).kind == RowKind::Place);
    }

    void remembersWhereEachHopWas() {
        ScrollMemory memory;
        memory.remember(Hop::Entry, {u"a"_s, 7});
        QCOMPARE(memory.of(Hop::Entry), (ListPosition{u"a"_s, 7}));
        QCOMPARE(memory.of(Hop::Exit), std::nullopt);
        memory.reset(Hop::Entry);
        QCOMPARE(memory.of(Hop::Entry), ListPosition());
        // It still opens at the chosen place.
        QCOMPARE(memory.of(Hop::Exit), std::nullopt);
        memory.remember(Hop::Entry, {u"a"_s, 7});
        memory.reset(Hop::Exit);
        QCOMPARE(memory.of(Hop::Entry), ListPosition());
        QCOMPARE(memory.of(Hop::Exit), ListPosition());
    }

    void foldsAnEmptyList() {
        Page page;
        page.unfold(u"Nordic"_s);
        page.stored[0].locations.clear();
        page.update();
        QVERIFY(!page.row(u"Nordic"_s).isOpen);
        // It stays folded when something is added.
        page.stored[0].locations = {gothenburg};
        page.update();
        QVERIFY(!page.row(u"Nordic"_s).isOpen);
        // A choice in it doesn't unfold it while the page is open.
        page.chosen.own = gothenburg;
        page.update();
        QVERIFY(!page.row(u"Nordic"_s).isOpen);
        page.open.clear();
        page.update();
        QVERIFY(page.row(u"Nordic"_s).isOpen);
    }
};

QTEST_GUILESS_MAIN(LocationRowsTest)
#include "tst_location-rows.moc"
