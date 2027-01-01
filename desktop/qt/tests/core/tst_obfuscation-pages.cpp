// SPDX-License-Identifier: GPL-3.0-or-later
// "Anti-censorship" and its pages with ports.
#include "settings/obfuscation-pages.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

namespace {

const QList<relays::PortRange> ranges{{53, 53}, {4000, 33433}, {51820, 51820}};

} // namespace

class ObfuscationPagesTest : public QObject {
    Q_OBJECT

private slots:
    void listsTheMethods() {
        const Catalog catalog;
        const auto rows = methodRows({.mode = ObfuscationMode::Lwo, .lwoPort = 53}, catalog);
        QStringList titles;
        for (const auto &row : rows) {
            titles << row.title;
            QCOMPARE(row.isChosen, row.mode == ObfuscationMode::Lwo);
            QCOMPARE(row.port.isEmpty(), !row.page);
            QCOMPARE(row.openText.isEmpty(), !row.page);
        }
        QCOMPARE(titles, (QStringList{u"Automatic"_s, u"WireGuard port"_s, u"LWO"_s, u"QUIC"_s,
                                      u"Shadowsocks"_s, u"UDP-over-TCP"_s, u"None"_s}));
        QCOMPARE(rows.at(1).port, u"Port: Automatic"_s);
        QCOMPARE(rows.at(1).openText, u"WireGuard port settings"_s);
        QCOMPARE(rows.at(2).port, u"Port: 53"_s);
        QCOMPARE(rows.at(2).help,
                 u"Port: 53, Use the right arrow key to focus the settings button."_s);
        QCOMPARE(rows.at(2).page, Route::Lwo);
        // One of a newer service is none of these.
        for (const auto &row : methodRows({.mode = ObfuscationMode::Unknown}, catalog))
            QVERIFY(!row.isChosen);
    }

    void showsTheOneThatIsChosen() {
        const Catalog catalog;
        const Obfuscation stored{
            .udp2tcpPort = 443, .shadowsocksPort = 53, .wireGuardPort = 5000, .lwoPort = 51820};
        const auto page = [&](Route route) { return portPage(route, stored, ranges, catalog); };
        const auto wireGuard = page(Route::WireguardPort);
        QCOMPARE(wireGuard.title, u"WireGuard port"_s);
        QCOMPARE(wireGuard.helpIcon, u"vpn-key"_s);
        QCOMPARE(wireGuard.ports, (QList<int>{0, 51820, 53}));
        QCOMPARE(wireGuard.otherPort, u"5000"_s);
        QCOMPARE(wireGuard.footer, u"Valid ranges: 53, 4000-33433, 51820"_s);
        QCOMPARE(wireGuard.help.last(), u"The custom port can be any value inside the valid "
                                        "ranges: 53, 4000-33433, 51820."_s);
        const auto lwo = page(Route::Lwo);
        QCOMPARE(lwo.title, u"LWO"_s);
        QCOMPARE(lwo.helpIcon, u"tune"_s);
        QCOMPARE(lwo.port, 51820);
        QCOMPARE(lwo.otherPort, QString());
        // Any port, also one that is a choice of its own elsewhere.
        const auto shadowsocks = page(Route::Shadowsocks);
        QCOMPARE(shadowsocks.ports, QList<int>{0});
        QCOMPARE(shadowsocks.otherPort, u"53"_s);
        QCOMPARE(shadowsocks.footer, u"Valid range: 1 - 65535"_s);
        const auto udp = page(Route::UdpOverTcp);
        QCOMPARE(udp.helpIcon, u"tune"_s);
        QCOMPARE(udp.ports, (QList<int>{0, 80, 443, 5001}));
        QCOMPARE(udp.port, 443);
        QVERIFY(!udp.takesOthers && udp.footer.isEmpty());
        // Set with the command line, and not in the list.
        QCOMPARE(portPage(Route::UdpOverTcp, {.udp2tcpPort = 81}, ranges, catalog).otherPort,
                 QString());
    }

    void changesOnlyOnePort() {
        const Obfuscation stored{.mode = ObfuscationMode::Quic, .lwoPort = 53};
        QCOMPARE(withPort(stored, Route::WireguardPort, 5000).wireGuardPort, 5000u);
        QCOMPARE(withPort(stored, Route::Shadowsocks, 5000).shadowsocksPort, 5000u);
        QCOMPARE(withPort(stored, Route::UdpOverTcp, 80).udp2tcpPort, 80u);
        const auto changed = withPort(stored, Route::Lwo, 0);
        QCOMPARE(changed, (Obfuscation{.mode = ObfuscationMode::Quic}));
    }

    void takesOnlyPortsInTheRanges() {
        for (const auto route : {Route::WireguardPort, Route::Lwo}) {
            QCOMPARE(portOf(route, u"53"_s, ranges), 53u);
            QCOMPARE(portOf(route, u"4000"_s, ranges), 4000u);
            QCOMPARE(portOf(route, u"33433"_s, ranges), 33433u);
            for (const auto &text : {u""_s, u"0"_s, u"54"_s, u"3999"_s, u"33434"_s, u"80x"_s})
                QVERIFY2(!portOf(route, text, ranges), qPrintable(text));
            QVERIFY(!portOf(route, u"53"_s, {}));
        }
        QCOMPARE(portOf(Route::Shadowsocks, u"65535"_s, {}), 65535u);
        QVERIFY(!portOf(Route::Shadowsocks, u"65536"_s, ranges));
        QVERIFY(!portOf(Route::Shadowsocks, u"0"_s, ranges));
    }
};

QTEST_GUILESS_MAIN(ObfuscationPagesTest)
#include "tst_obfuscation-pages.moc"
