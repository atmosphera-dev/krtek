// SPDX-License-Identifier: GPL-3.0-or-later
// The addresses are those of ip.spec.ts. Its cases about subnets have no counterpart: the app only compares
// with fixed ones, which `tellsLocalAddresses` tries.
#include "settings/loose-address.h"
#include "settings/settings-texts.h"
#include "settings/vpn-page.h"
#include "settings/dns-options.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

class VpnPageTest : public QObject {
    Q_OBJECT

private slots:
    void readsAddresses() {
        for (const auto &text :
             {u"193.138.218.74"_s, u"1.1.1.1"_s, u"001.1.01.1"_s, u"0:1:2:3:4:5:6:7"_s,
              u"00:11:22:33:44:55:66:77"_s, u"000:111:222:333:444:555:666:777"_s,
              u"0000:1111:2222:3333:4444:5555:6666:7777"_s, u"ffff::"_s, u"::ff:2233"_s,
              u"1:2:3:4::5:6:7:8"_s, u"::ffff:193.138.218.74"_s, u"64:ff9b::192.0.2.1"_s,
              u"1:2:3:4:5:6:1.2.3.4"_s})
            QVERIFY2(addressKind(text) == AddressKind::Public, qPrintable(text));
        for (const auto &text : {u""_s,
                                 u"127.0.0.0.1"_s,
                                 u"10.0.0.256"_s,
                                 u"192.168.1"_s,
                                 u"0.0.0.a1"_s,
                                 u"0.0.0."_s,
                                 u"0.0..0"_s,
                                 u"0. 0.0.0"_s,
                                 u"0.a.0.0.0"_s,
                                 u" 1.1.1.1"_s,
                                 u"1.1.1.1\n"_s,
                                 u"00:11:22:33:44:55:66:77:88"_s,
                                 u"00:11:22:33:44:55:66"_s,
                                 u"ff::ff::ff"_s,
                                 u"ff::ff::"_s,
                                 u"::ff::"_s,
                                 u"00:11:22:33:44:55:66:gg"_s,
                                 u"13245:11:22:33:44:55:66:77"_s,
                                 u"::1g"_s,
                                 u"gg:11:22:33:44:55:66:77:88"_s,
                                 u"::ffff:192.0.2"_s,
                                 u"::ffff:192.0.2.256"_s,
                                 u"::ffff:192.0.02.1"_s,
                                 u"1:2:3:4:5:6:7:1.2.3.4"_s,
                                 u"1.2.3.4::"_s,
                                 u"nonsense"_s})
            QVERIFY2(addressKind(text) == AddressKind::Invalid, qPrintable(text));
    }

    void tellsLocalAddresses() {
        for (const auto &text :
             {u"10.0.0.0"_s, u"10.255.255.255"_s, u"172.16.0.0"_s, u"172.31.255.255"_s,
              u"192.168.0.0"_s, u"192.168.255.255"_s, u"169.254.3.4"_s, u"127.0.0.1"_s, u"::1"_s,
              u"fe80::1"_s, u"febf::"_s, u"fc00::"_s, u"fdff::1"_s, u"::ffff:192.168.0.1"_s,
              u"::ffff:7f00:1"_s})
            QVERIFY2(addressKind(text) == AddressKind::Local, qPrintable(text));
        for (const auto &text :
             {u"9.255.255.255"_s, u"11.0.0.0"_s, u"172.15.0.0"_s, u"172.15.255.255"_s,
              u"172.32.0.0"_s, u"192.167.0.0"_s, u"192.167.255.255"_s, u"192.169.0.0"_s, u"::2"_s,
              u"fec0::"_s, u"fe00::"_s, u"fbff::"_s})
            QVERIFY2(addressKind(text) == AddressKind::Public, qPrintable(text));
    }

    void showsTheSettings() {
        const Catalog catalog;
        Settings settings;
        settings.relay = RelayChoice{.ipVersion = relays::IpVersion::V6};
        settings.tunnelOptions.enableIpv6 = true;
        settings.tunnelOptions.mtu = 1300;
        settings.obfuscation.mode = ObfuscationMode::WireGuardPort;
        auto page = vpnPage(settings, catalog);
        QVERIFY(page.canBlock && page.ipv6 && page.quantumResistant && page.canChooseIpVersion);
        QCOMPARE(page.antiCensorship, u"WireGuard port"_s);
        QCOMPARE(page.ipVersions.at(page.ipVersion), u"IPv6"_s);
        QCOMPARE(page.mtu, u"1300"_s);
        QCOMPARE(page.mtuHelp, u"Set WireGuard MTU value. Valid range: 1280 - 1420."_s);

        // What a newer service has stored, and a server of the user's own.
        settings.tunnelOptions = {};
        settings.tunnelOptions.quantumResistance = QuantumResistance::Unknown;
        settings.obfuscation.mode = ObfuscationMode::Unknown;
        settings.relay = CustomRelay{};
        page = vpnPage(settings, catalog);
        QVERIFY(!page.quantumResistant && page.canChooseIpVersion);
        QCOMPARE(page.antiCensorship, u"Automatic"_s);
        QCOMPARE(page.ipVersion, 0);
        QCOMPARE(page.mtu, QString());
        settings.relay = {};
        QVERIFY(!vpnPage(settings, catalog).canChooseIpVersion);
    }

    void namesTheWaysAroundCensorship() {
        const Catalog catalog;
        using enum ObfuscationMode;
        const QList<std::pair<ObfuscationMode, QString>> names{
            {Auto, u"Automatic"_s},          {Off, u"Off"_s},   {Udp2Tcp, u"UDP-over-TCP"_s},
            {Shadowsocks, u"Shadowsocks"_s}, {Quic, u"QUIC"_s}, {Lwo, u"LWO"_s}};
        for (const auto &[mode, name] : names)
            QCOMPARE(obfuscationName(mode, catalog), name);
    }

    void showsNoBlockerWithCustomDns() {
        const Catalog catalog;
        DnsOptions dns{.blockAds = true, .blockSocialMedia = true};
        const auto areOn = [&] {
            QStringList titles;
            for (const auto &row : blockerRows(dns, catalog)) {
                if (row.isOn)
                    titles << row.title;
            }
            return titles;
        };
        QCOMPARE(areOn(), (QStringList{u"Ads"_s, u"Social media"_s}));
        dns.state = DnsState::Unknown;
        QCOMPARE(areOn().size(), 2);
        dns.state = DnsState::Custom;
        QCOMPARE(areOn(), QStringList());
        QVERIFY(!vpnPage({.tunnelOptions = {.dns = dns}}, catalog).canBlock);
        const auto rows = blockerRows(dns, catalog);
        QCOMPARE(rows.size(), 6);
        for (const auto &row : rows)
            QCOMPARE(row.help.isEmpty(), row.title != u"Malware");
    }

    void takesOnlyMtusThatWork() {
        QCOMPARE(mtuOf(u""_s), 0u);
        QCOMPARE(mtuOf(u"1280"_s), 1280u);
        QCOMPARE(mtuOf(u"1420"_s), 1420u);
        for (const auto &text : {u"0"_s, u"99"_s, u"1279"_s, u"1421"_s, u"99999999999"_s})
            QVERIFY(!mtuOf(text));
        QCOMPARE(digitsOf(u" 1x2.8\u0664 0"_s), u"1280"_s);
    }

    void choosesIpVersions() {
        QCOMPARE(ipVersionAt(0), std::nullopt);
        QCOMPARE(ipVersionAt(1), relays::IpVersion::V4);
        QCOMPARE(ipVersionAt(2), relays::IpVersion::V6);
    }
};

QTEST_GUILESS_MAIN(VpnPageTest)
#include "tst_vpn-page.moc"
