// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/home/connection-details.spec.ts.
#include "home/connection-details.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::home;

namespace {

const tunnel::Endpoint server{u"203.0.113.14:51820"_s, tunnel::Protocol::Udp};
const QList<relays::Country> countries{
    {.name = u"Canada"_s, .code = u"ca"_s, .cities = {{.name = u"Vancouver"_s, .code = u"van"_s}}}};

tunnel::State connected(const tunnel::Relay &relay) {
    return {.phase = tunnel::Phase::Connected, .relay = relay};
}

settings::Settings selecting(const relays::LocationChoice &location) {
    settings::Settings settings;
    settings.relay = settings::RelayChoice{.location = location};
    settings.customLists = {{.id = u"list"_s, .name = u"My list"_s}};
    return settings;
}

} // namespace

class ConnectionDetailsTest : public QObject {
    Q_OBJECT

private slots:
    void showsTheFirstAddressThatTrafficGoesTo() {
        tunnel::Relay relay{.endpoint = server};
        QCOMPARE(inAddress(connected(relay)), u"203.0.113.14:51820 UDP"_s);
        relay.entry = tunnel::Endpoint{u"203.0.113.20:53"_s, tunnel::Protocol::Udp};
        QCOMPARE(inAddress(connected(relay)), u"203.0.113.20:53 UDP"_s);
        relay.obfuscation =
            tunnel::ObfuscationEndpoint{.endpoint = {u"[2001:db8::1]:443"_s, tunnel::Protocol::Tcp},
                                        .type = tunnel::Obfuscation::Udp2Tcp};
        QCOMPARE(inAddress(connected(relay)), u"[2001:db8::1]:443 TCP"_s);
    }

    void hasNoAddressWithoutAConnection() {
        QCOMPARE(inAddress({.phase = tunnel::Phase::Disconnected}), QString());
        QCOMPARE(inAddress({.phase = tunnel::Phase::Connecting}), QString());
    }

    void showsTheOwnAddressOnlyWithAConnection() {
        const tunnel::Location place{.ipv4 = u"198.51.100.16"_s, .ipv6 = u"2001:db8::1"_s};
        QCOMPARE(connectionDetails(connected({.endpoint = server}), place),
                 (ConnectionDetails{u"203.0.113.14:51820 UDP"_s, place.ipv4, place.ipv6}));
        QCOMPARE(connectionDetails({.phase = tunnel::Phase::Connecting}, {}), ConnectionDetails());
        QCOMPARE(connectionDetails({.phase = tunnel::Phase::Disconnected}, place),
                 ConnectionDetails());
    }

    void namesBothServersOfAMultihopConnection() {
        const Catalog catalog;
        QCOMPARE(hostnameText(u"ca-van-wg-202"_s, {}, catalog), u"ca-van-wg-202"_s);
        QCOMPARE(hostnameText(u"ca-van-wg-202"_s, u"se-got-wg-001"_s, catalog),
                 u"ca-van-wg-202 via se-got-wg-001"_s);
        QCOMPARE(hostnameText({}, {}, catalog), QString());
    }

    void joinsWhatIsKnownAboutAPlace() {
        const Catalog catalog;
        QCOMPARE(internetLocation(tunnel::Location{.country = u"Canada"_s, .city = u"Vancouver"_s},
                                  catalog),
                 u"Canada, Vancouver"_s);
        QCOMPARE(internetLocation(tunnel::Location{.country = u"Canada"_s}, catalog), u"Canada"_s);
        QCOMPARE(internetLocation({}, catalog), QString());
    }

    void namesTheSelectedLocation_data() {
        QTest::addColumn<relays::LocationChoice>("location");
        QTest::addColumn<QString>("name");
        const auto row = [](const char *name, const relays::LocationChoice &location,
                            const QString &shown) { QTest::newRow(name) << location << shown; };
        row("any", {}, u"Automatic"_s);
        row("list", relays::LocationId{.customList = u"list"_s}, u"My list"_s);
        row("no such list", relays::LocationId{.customList = u"gone"_s}, u"Unknown"_s);
        row("country", relays::LocationId{.country = u"ca"_s}, u"Canada"_s);
        row("no such country", relays::LocationId{.country = u"xx"_s}, u"Unknown"_s);
        row("city", relays::LocationId{.country = u"ca"_s, .city = u"van"_s}, u"Vancouver"_s);
        row("no such city", relays::LocationId{.country = u"ca"_s, .city = u"xxx"_s}, u"Unknown"_s);
        row("server",
            relays::LocationId{
                .country = u"ca"_s, .city = u"van"_s, .hostname = u"ca-van-wg-202"_s},
            u"Vancouver (ca-van-wg-202)"_s);
    }
    void namesTheSelectedLocation() {
        QFETCH(relays::LocationChoice, location);
        QTEST(selectedLocationName(selecting(location), countries, Catalog()), "name");
    }

    void namesAServerOfTheUser() {
        settings::Settings settings;
        settings.relay = settings::CustomRelay{u"192.0.2.1"_s};
        QCOMPARE(selectedLocationName(settings, countries, Catalog()), u"Custom"_s);
    }

    void doesNotNameWhatItCanNotRead() {
        settings::Settings settings;
        settings.relay = std::monostate();
        QCOMPARE(selectedLocationName(settings, countries, Catalog()), u"Unknown"_s);
    }

    void keepsThePlaceWhileNothingIsSaidAboutIt() {
        const tunnel::Location home{.country = u"Sweden"_s};
        const tunnel::Location there{.country = u"Canada"_s, .city = u"Vancouver"_s};
        const auto settings = selecting(relays::LocationId{.country = u"ca"_s, .city = u"van"_s});
        const auto after = [&](const tunnel::State &state) {
            return placeAfter(home, state, settings, countries);
        };
        QCOMPARE(after({.phase = tunnel::Phase::Error}), home);
        QCOMPARE(after({.phase = tunnel::Phase::Disconnected}), home);
        QCOMPARE(after({.phase = tunnel::Phase::Disconnected, .location = there}), there);
        QCOMPARE(after({.phase = tunnel::Phase::Disconnecting}), std::nullopt);
        QCOMPARE(after(connected({.endpoint = server, .location = home})), home);
        // No server has been chosen yet, but the user has chosen a place.
        QCOMPARE(after({.phase = tunnel::Phase::Connecting}), there);
        QCOMPARE(placeAfter(home, {.phase = tunnel::Phase::Connecting}, selecting({}), countries),
                 std::nullopt);
    }
};

QTEST_APPLESS_MAIN(ConnectionDetailsTest)
#include "tst_connection-details.moc"
