// SPDX-License-Identifier: GPL-3.0-or-later
// "Filter", and the filters that are shown above the servers (F-96, F-133).
#include "locations/server-filter.h"
#include "place-fixtures.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::locations;
using namespace krtek::locations::fixtures;
using relays::Ownership;
using settings::Multihop;
using settings::RelayChoice;

namespace {

const Catalog catalog;
const QString rentedA = u"Rented A"_s;
const QString rentedB = u"Rented B"_s;

// Each with whether it is on.
QStringList shown(const ServerFilter &filter) {
    QStringList shown;
    for (const auto &row : filter.rows(catalog))
        shown << (row.isOn ? u"+"_s : u"-"_s) + row.name;
    return shown;
}

ServerFilter started(const RelayChoice &stored = {}) {
    ServerFilter filter;
    filter.start(stored, servers());
    return filter;
}

QStringList chips(Hop hop, const settings::Settings &settings) {
    QStringList texts;
    for (const auto &chip : filterChips(hop, settings, servers(), catalog))
        texts << chip.text;
    return texts;
}

} // namespace

class ServerFilterTest : public QObject {
    Q_OBJECT

private slots:
    void listsTheProviders() {
        QCOMPARE(providersOf(servers(), Ownership::Any, catalog),
                 (QStringList{u"Own"_s, rentedA, rentedB}));
        QCOMPARE(providersOf(servers(), Ownership::Rented, catalog),
                 (QStringList{rentedA, rentedB}));
        QCOMPARE(providersOf(servers(), Ownership::MullvadOwned, catalog), QStringList{u"Own"_s});
    }

    void startsWithWhatIsStored() {
        QCOMPARE(shown(started()),
                 (QStringList{u"+All providers"_s, u"+Own"_s, u"+Rented A"_s, u"+Rented B"_s}));
        // One that has no servers any more is not there.
        QCOMPARE(
            shown(started({.providers = {rentedB, u"Gone"_s}, .ownership = Ownership::Rented})),
            (QStringList{u"-All providers"_s, u"-Rented A"_s, u"+Rented B"_s}));
    }

    void savesAllProvidersAsNone() {
        auto filter = started();
        QCOMPARE(filter.applied({.providers = {u"Own"_s}}).providers, QStringList());
        filter.toggle(rentedB);
        QCOMPARE(filter.applied({}).providers, (QStringList{u"Own"_s, rentedA}));
        filter.toggle(rentedB);
        QCOMPARE(filter.applied({}).providers, QStringList());
        // Only the ownership limits them.
        filter.setOwnership(Ownership::Rented);
        QCOMPARE(filter.applied({}).providers, QStringList());
        QCOMPARE(filter.applied({}).ownership, Ownership::Rented);
    }

    void turnsAllOnAndOff() {
        auto filter = started({.providers = {rentedA}});
        filter.toggle({});
        QVERIFY(filter.canApply());
        QCOMPARE(shown(filter).first(), u"+All providers"_s);
        filter.toggle({});
        QCOMPARE(shown(filter),
                 (QStringList{u"-All providers"_s, u"-Own"_s, u"-Rented A"_s, u"-Rented B"_s}));
        QVERIFY(!filter.canApply());
    }

    void leavesOutProvidersOfTheOtherKind() {
        auto filter = started({.providers = {u"Own"_s, rentedA}});
        filter.setOwnership(Ownership::Rented);
        QCOMPARE(filter.applied({}).providers, QStringList{rentedA});
        filter.toggle(rentedA);
        QVERIFY(!filter.canApply());
        // It was only hidden.
        filter.setOwnership(Ownership::Any);
        QVERIFY(filter.canApply());
        QCOMPARE(filter.applied({}).providers, QStringList{u"Own"_s});
        QCOMPARE(filter.ownership(), Ownership::Any);
    }

    void keepsWhatItDoesNotShow() {
        const RelayChoice stored{.location = gothenburg,
                                 .entryLocation = malmo,
                                 .providers = {u"Own"_s},
                                 .multihop = Multihop::Always,
                                 .ipVersion = relays::IpVersion::V4,
                                 .allowedIps = {u"10.0.0.0/8"_s},
                                 .entryProviders = {u"X"_s},
                                 .entryOwnership = Ownership::Rented};
        auto expected = stored;
        expected.providers.clear();
        QCOMPARE(started().applied(stored), expected);
        QCOMPARE(withoutFilter(stored, Hop::Exit, u"providers"_s), expected);
        expected = stored;
        expected.ownership = Ownership::Rented;
        QCOMPARE(withoutFilter(expected, Hop::Exit, u"ownership"_s), stored);
        QCOMPARE(withoutFilter(stored, Hop::Exit, u"daita"_s), stored);
        expected = stored;
        expected.entryProviders.clear();
        QCOMPARE(withoutFilter(stored, Hop::Entry, u"providers"_s), expected);
        expected = stored;
        expected.entryOwnership = Ownership::Any;
        QCOMPARE(withoutFilter(stored, Hop::Entry, u"ownership"_s), expected);
    }

    void followsNewServers() {
        auto filter = started();
        auto list = servers();
        list.countries.removeFirst();
        filter.setRelays(list);
        QCOMPARE(shown(filter), (QStringList{u"+All providers"_s, u"+Own"_s, u"+Rented B"_s}));
        QCOMPARE(filter.applied({}).providers, QStringList());
    }

    void waitsForTheServers() {
        ServerFilter filter;
        filter.start({.providers = {rentedB}, .ownership = Ownership::Rented}, {});
        QVERIFY(!filter.canApply());
        filter.setRelays(servers());
        QCOMPARE(shown(filter), (QStringList{u"-All providers"_s, u"-Rented A"_s, u"+Rented B"_s}));
        // What the user has changed stays.
        filter.toggle(rentedA);
        filter.setRelays(servers());
        QCOMPARE(filter.applied({}).providers, (QStringList{rentedA, rentedB}));
        // All of them are also those that come later.
        filter.start({}, {});
        filter.setRelays(servers());
        QCOMPARE(shown(filter).first(), u"+All providers"_s);
        QCOMPARE(filter.applied({}).providers, QStringList());
    }

    void showsTheFiltersInUse() {
        settings::Settings settings;
        settings.relay = RelayChoice{.multihop = Multihop::Never};
        QCOMPARE(chips(Hop::Exit, settings), QStringList());
        settings.relay = RelayChoice{.providers = {rentedA, u"Own"_s, u"Gone"_s},
                                     .ownership = Ownership::Rented,
                                     .multihop = Multihop::Never};
        // As many as the ownership leaves.
        QCOMPARE(chips(Hop::Exit, settings), (QStringList{u"Rented"_s, u"Providers: 1"_s}));
        // A screen reader says which one it is, and what its cross does.
        for (const auto &chip : filterChips(Hop::Exit, settings, servers(), catalog)) {
            QCOMPARE(chip.name, chip.text);
            QVERIFY(chip.description.startsWith(u"Clear"));
        }
        settings.relay = RelayChoice{.ownership = Ownership::MullvadOwned};
        QCOMPARE(chips(Hop::Exit, settings), QStringList{u"Owned"_s});
        const auto rows = filterChips(Hop::Exit, settings, servers(), catalog);
        QVERIFY(rows.first().canRemove);
        QCOMPARE(rows.first().description, u"Clear ownership filter"_s);
        // Every provider by name is no filter.
        settings.relay = RelayChoice{.providers = {rentedA, rentedB, u"Own"_s}};
        QCOMPARE(chips(Hop::Exit, settings), QStringList());
    }

    void showsTheFiltersOfTheHop() {
        settings::Settings settings;
        settings.relay = RelayChoice{.providers = {rentedA},
                                     .multihop = Multihop::Always,
                                     .entryProviders = {rentedA, rentedB},
                                     .entryOwnership = Ownership::Rented};
        QCOMPARE(chips(Hop::Exit, settings), QStringList{u"Providers: 1"_s});
        QCOMPARE(chips(Hop::Entry, settings), (QStringList{u"Rented"_s, u"Providers: 2"_s}));
    }

    void showsWhatTheFirstServerHasToDo() {
        settings::Settings settings;
        settings.tunnelOptions.daita = true;
        settings.obfuscation.mode = settings::ObfuscationMode::Quic;
        settings.relay = RelayChoice{.multihop = Multihop::Never};
        QCOMPARE(chips(Hop::Exit, settings),
                 (QStringList{u"Setting: DAITA"_s, u"Obfuscation: QUIC"_s}));
        QVERIFY(!filterChips(Hop::Exit, settings, servers(), catalog).first().canRemove);
        settings.relay = RelayChoice{.multihop = Multihop::Always};
        QCOMPARE(chips(Hop::Exit, settings), QStringList());
        settings.obfuscation.mode = settings::ObfuscationMode::Lwo;
        QCOMPARE(chips(Hop::Entry, settings),
                 (QStringList{u"Setting: DAITA"_s, u"Obfuscation: LWO"_s}));
        settings.relay = RelayChoice{.multihop = Multihop::WhenNeeded};
        QCOMPARE(chips(Hop::Exit, settings), QStringList());
        settings.obfuscation.mode = settings::ObfuscationMode::Shadowsocks;
        settings.relay = RelayChoice{.multihop = Multihop::Never};
        QCOMPARE(chips(Hop::Exit, settings), QStringList{u"Setting: DAITA"_s});
    }
};

QTEST_GUILESS_MAIN(ServerFilterTest)
#include "tst_server-filter.moc"
