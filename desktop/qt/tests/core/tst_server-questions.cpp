// SPDX-License-Identifier: GPL-3.0-or-later
// What the service is asked, and which servers of its answer are listed (F-129, F-130). And how the choice for
// one hop changes the other (F-134).
#include "locations/server-questions.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::locations;
using relays::QueryKind;
using settings::Multihop;
using settings::RelayChoice;

namespace {

const relays::LocationId sweden{.country = u"se"_s};
const relays::LocationId berlin{.country = u"de"_s, .city = u"ber"_s};
const relays::LocationId server{.country = u"de"_s, .city = u"ber"_s, .hostname = u"de-ber-1"_s};
const relays::LocationId list{.customList = u"1"_s};

settings::Settings settingsWith(Multihop multihop, const relays::LocationChoice &exit = sweden,
                                const relays::LocationChoice &entry = berlin) {
    settings::Settings settings;
    settings.relay = RelayChoice{.location = exit,
                                 .entryLocation = entry,
                                 .providers = {u"A"_s},
                                 .ownership = relays::Ownership::Rented,
                                 .multihop = multihop,
                                 .ipVersion = relays::IpVersion::V6,
                                 .entryProviders = {u"B"_s},
                                 .entryOwnership = relays::Ownership::MullvadOwned};
    settings.tunnelOptions.daita = true;
    settings.obfuscation = {.mode = settings::ObfuscationMode::Quic, .lwoPort = 53};
    return settings;
}

} // namespace

class ServerQuestionsTest : public QObject {
    Q_OBJECT

private slots:
    void asksAboutOneServer() {
        for (const auto &[multihop, kind] : {std::pair(Multihop::Never, QueryKind::SingleHop),
                                             std::pair(Multihop::WhenNeeded, QueryKind::AutoHop)}) {
            const auto settings = settingsWith(multihop);
            const auto question = questionFor(Hop::Exit, settings);
            QVERIFY(question);
            QCOMPARE(question->kind, kind);
            const auto &entry = question->entry;
            // Not about the place that is chosen now: the user wants to see the others.
            QCOMPARE(entry.general, (relays::ExitQuery{.providers = {u"A"_s},
                                                       .ownership = relays::Ownership::Rented}));
            QVERIFY(entry.daita);
            QCOMPARE(entry.ipVersion, relays::IpVersion::V6);
            QCOMPARE(entry.obfuscation, settings.obfuscation);
            QCOMPARE(question->exit, relays::ExitQuery());
            QVERIFY(!questionFor(Hop::Entry, settings));
        }
    }

    void asksAboutEachOfTwoServers() {
        const auto settings = settingsWith(Multihop::Always);
        const auto entry = questionFor(Hop::Entry, settings);
        QCOMPARE(entry->kind, QueryKind::MultihopEntry);
        QCOMPARE(entry->entry.general.location, std::nullopt);
        QCOMPARE(entry->exit.location, sweden);
        const auto exit = questionFor(Hop::Exit, settings);
        QCOMPARE(exit->kind, QueryKind::MultihopExit);
        QCOMPARE(exit->entry.general.location, berlin);
        QCOMPARE(exit->exit.location, std::nullopt);
        for (const auto &question : {entry, exit}) {
            QCOMPARE(question->exit.providers, QStringList{u"A"_s});
            QCOMPARE(question->exit.ownership, relays::Ownership::Rented);
            QCOMPARE(question->entry.general.providers, QStringList{u"B"_s});
            QCOMPARE(question->entry.general.ownership, relays::Ownership::MullvadOwned);
            QVERIFY(question->entry.daita);
        }
    }

    // As RelayQuery::from(Settings) in mullvad-relay-selector.
    void usesTheFilterOfTheEntryOnlyForAChosenOne() {
        const auto settings = settingsWith(Multihop::Always, sweden, std::nullopt);
        QCOMPARE(questionFor(Hop::Exit, settings)->entry.general, relays::ExitQuery());
        // Whatever is chosen here gets the filter.
        QCOMPARE(questionFor(Hop::Entry, settings)->entry.general.providers, QStringList{u"B"_s});
    }

    // The old app took a list as any place. The service knows what is in it.
    void asksWithTheListOfTheOtherHop() {
        auto settings = settingsWith(Multihop::Always, list, list);
        settings.customLists = {{.id = u"2"_s}, {.id = u"1"_s, .locations = {berlin}}};
        const auto entry = questionFor(Hop::Entry, settings);
        const auto exit = questionFor(Hop::Exit, settings);
        QCOMPARE(entry->exit.location, list);
        QCOMPARE(exit->entry.general.location, list);
        for (const auto &question : {entry, exit})
            QCOMPARE(listsIn(*question, settings), QList{settings.customLists.last()});
        const auto withoutList = settingsWith(Multihop::Always);
        QVERIFY(listsIn(*questionFor(Hop::Exit, withoutList), settings).isEmpty());
    }

    void knowsTheServersThatTheOtherHopNeeds() {
        const relays::Partitions answer{
            .matches = {{.hostname = u"fits"_s}},
            .discards = {{.hostname = u"off"_s, .inactive = true},
                         {.hostname = u"other-hop"_s, .conflictWithOtherHop = true}}};
        QCOMPARE(takenServers(answer), QSet<QString>{u"other-hop"_s});
    }

    void asksWithTheDefaultsForAServerOfTheUsersOwn() {
        settings::Settings settings;
        settings.relay = settings::CustomRelay{u"host"_s};
        QCOMPARE(questionFor(Hop::Exit, settings)->kind, QueryKind::AutoHop);
        QVERIFY(!questionFor(Hop::Entry, settings));
    }

    void movesOnlyWhatFitsTheOtherHop() {
        const relays::RelayList relays{
            .countries = {
                {.code = u"de"_s,
                 .cities = {{.code = u"ber"_s,
                             .relays = {{.hostname = u"de-ber-1"_s}, {.hostname = u"de-ber-2"_s}}},
                            {.code = u"fra"_s, .relays = {{.hostname = u"de-fra-1"_s}}}}},
                {.code = u"se"_s,
                 .cities = {{.code = u"ber"_s, .relays = {{.hostname = u"se-1"_s}}}}}}};
        const relays::LocationId germany{.country = u"de"_s};
        const relays::LocationId server2{
            .country = u"de"_s, .city = u"ber"_s, .hostname = u"de-ber-2"_s};
        const auto fits = [&relays](const relays::LocationId &place,
                                    const relays::Partitions &answer,
                                    const relays::LocationChoice &exit = {}) {
            return canMoveTo(Hop::Entry, place, {.location = exit}, relays, answer);
        };
        const relays::Partitions onlySecond{
            .matches = {{.hostname = u"de-ber-2"_s}},
            .discards = {{.hostname = u"de-ber-1"_s, .daita = true}}};
        QVERIFY(fits(germany, onlySecond) && fits(berlin, onlySecond) && fits(server2, onlySecond));
        QVERIFY(!fits(server, onlySecond) && !fits(sweden, onlySecond));
        QVERIFY(!fits(germany, {}));
        // The exit gives up its server, but not a city.
        const relays::Partitions taken{
            .discards = {{.hostname = u"de-ber-1"_s, .conflictWithOtherHop = true}}};
        QVERIFY(fits(server, taken, server));
        QVERIFY(!fits(server, taken, berlin) && !fits(berlin, taken, berlin));
    }

    void listsServersThatAreOnlyOffNow() {
        const relays::Partitions answer{
            .matches = {{.hostname = u"fits"_s}},
            .discards = {{.hostname = u"off"_s, .inactive = true},
                         {.hostname = u"other-hop"_s, .conflictWithOtherHop = true},
                         {.hostname = u"both"_s, .inactive = true, .conflictWithOtherHop = true},
                         {.hostname = u"provider"_s, .inactive = true, .providers = true},
                         {.hostname = u"daita"_s, .daita = true, .conflictWithOtherHop = true},
                         {.hostname = u"location"_s, .location = true},
                         {.hostname = u"ownership"_s, .ownership = true},
                         {.hostname = u"ip"_s, .ipVersion = true},
                         {.hostname = u"obfuscation"_s, .obfuscation = true},
                         {.hostname = u"port"_s, .port = true}}};
        const QSet<QString> expected{u"fits"_s, u"off"_s, u"other-hop"_s, u"both"_s};
        QCOMPARE(listedServers(answer, Multihop::Always), expected);
        QCOMPARE(listedServers(answer, Multihop::WhenNeeded), expected);
        QCOMPARE(listedServers(answer, Multihop::Never), (QSet<QString>{u"fits"_s, u"off"_s}));
    }

    void changesOnlyThePlace() {
        const auto before = std::get<RelayChoice>(settingsWith(Multihop::Always).relay);
        auto expected = before;
        expected.location = server;
        QCOMPARE(withPlace(before, Hop::Exit, server), expected);
        expected = before;
        expected.entryLocation = server;
        QCOMPARE(withPlace(before, Hop::Entry, server), expected);
        QCOMPARE(chosenFor(Hop::Entry, before), berlin);
        QCOMPARE(chosenFor(Hop::Exit, before), sweden);
        expected = before;
        expected.multihop = Multihop::Never;
        QCOMPARE(withMultihop(before, Multihop::Never), expected);
    }

    void swapsTheServersOfTheHops() {
        const RelayChoice before{.location = server, .entryLocation = sweden};
        const auto swapped = withPlaceOrSwapped(before, Hop::Entry, server);
        QCOMPARE(swapped.entryLocation, server);
        QCOMPARE(swapped.location, sweden);
        QCOMPARE(withPlaceOrSwapped(swapped, Hop::Exit, server), before);
        // One hop can be anywhere. The old app left the server in both.
        const auto fromAny = withPlaceOrSwapped({.location = server}, Hop::Entry, server);
        QCOMPARE(fromAny.entryLocation, server);
        QCOMPARE(fromAny.location, std::nullopt);
        // A country has servers for both.
        const auto both = withPlaceOrSwapped({.location = berlin}, Hop::Entry, berlin);
        QCOMPARE(both.location, berlin);
        QCOMPARE(both.entryLocation, berlin);
        const auto other = withPlaceOrSwapped(before, Hop::Entry, berlin);
        QCOMPARE(other.location, server);
    }

    void knowsTheFirstHop() {
        QVERIFY(isFirst(Hop::Entry, Multihop::Always) && !isFirst(Hop::Exit, Multihop::Always));
        QVERIFY(isFirst(Hop::Exit, Multihop::Never) && !isFirst(Hop::Entry, Multihop::Never));
        QVERIFY(!isFirst(Hop::Exit, Multihop::WhenNeeded));
    }
};

QTEST_GUILESS_MAIN(ServerQuestionsTest)
#include "tst_server-questions.moc"
