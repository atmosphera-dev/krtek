// SPDX-License-Identifier: GPL-3.0-or-later
// The same cases as test/unit/private-networks/cidr.spec.ts, and so as Android's tests.
#include "private-networks/ip-range.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::networks;

class IpRangeTest : public QObject {
    Q_OBJECT

private slots:
    void acceptsRangesThatAreCompletelyLocal_data() {
        QTest::addColumn<QString>("text");
        for (const char *text :
             {"10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "fc00::/7",
              "fe80::/10", "192.168.240.10/32", "fd42::10/124", "fe80::10/128"})
            QTest::newRow(text) << QString::fromLatin1(text);
    }

    void acceptsRangesThatAreCompletelyLocal() {
        QFETCH(QString, text);
        const auto result = parseLocalCidr(text);
        QVERIFY(std::holds_alternative<Cidr>(result));
        QCOMPARE(formatCidr(std::get<Cidr>(result)), text);
    }

    void refusesOtherRanges_data() {
        QTest::addColumn<QString>("text");
        QTest::addColumn<bool>("isRange");
        for (const char *text : {"0.0.0.0/0", "10.0.0.0/7", "100.64.0.0/10", "203.0.113.0/24",
                                 "127.0.0.1/32", "224.0.0.0/4", "255.255.255.255/32", "::/0",
                                 "::1/128", "2001:db8::/32", "ff02::/16", "::ffff:10.0.0.1/128"})
            QTest::newRow(text) << QString::fromLatin1(text) << true;
        for (const char *text : {"",
                                 "localhost/32",
                                 "10.0.0.1",
                                 " 10.0.0.0/8",
                                 "10.0.0.0/+8",
                                 "010.0.0.0/8",
                                 "10.0.0.0/255.0.0.0",
                                 "10.0.0.0/33",
                                 "10.0.0.0/8/8",
                                 "10.0.0.0/",
                                 "10.0.0/8",
                                 "10.0.0.256/32",
                                 "fe80::%eth0/64",
                                 "fe80:::1/128",
                                 "fe80::1::2/128",
                                 "fe80::/129",
                                 "fe80:0:0:0:0:0:0::1/128",
                                 "1:2:3:4:5:6:7::8/128",
                                 "1:2:3:4:5:6:7/128",
                                 "12345::/16",
                                 "192.168.0.1::/64",
                                 "10.0.0.0/99999999999999999999"})
            QTest::newRow(text) << QString::fromLatin1(text) << false;
    }

    void refusesOtherRanges() {
        QFETCH(QString, text);
        QFETCH(bool, isRange);
        QCOMPARE(parseLocalCidr(text),
                 RangeResult(isRange ? RangeProblem::OutsideLocalScope : RangeProblem::Malformed));
    }

    void suggestsTheNetworkWithoutWideningIt() {
        QCOMPARE(parseLocalCidr(u"192.168.3.27/23"),
                 RangeResult(SuggestedRange{u"192.168.2.0/23"_s}));
        QCOMPARE(parseLocalCidr(u"fd42::1/64"), RangeResult(SuggestedRange{u"fd42::/64"_s}));
        QCOMPARE(parsePrefix(u"10.0.0.2/24"), (Cidr{.address = {10, 0, 0, 2}, .prefix = 24}));
    }

    void containsOnlyItsOwnFamily() {
        const auto range = std::get<Cidr>(parseNetwork(u"192.168.240.0/28"));
        QVERIFY(cidrContains(range, *parseAddress(u"192.168.240.15")));
        QVERIFY(!cidrContains(range, *parseAddress(u"192.168.240.16")));
        QVERIFY(!cidrContains(range, *parseAddress(u"fe80::10")));
    }

    void givesAnAddressOneSpelling_data() {
        QTest::addColumn<QString>("text");
        QTest::addColumn<QString>("spelling");
        QTest::newRow("long") << u"FE80:0000:0000:0000:0000:0000:0000:0010"_s << u"fe80::10"_s;
        QTest::newRow("IPv4 at the end") << u"fd42::192.168.0.1"_s << u"fd42::c0a8:1"_s;
        QTest::newRow("longest gap") << u"1:0:0:2:0:0:0:3"_s << u"1:0:0:2::3"_s;
        QTest::newRow("first of two gaps") << u"1:0:0:2:3:0:0:4"_s << u"1::2:3:0:0:4"_s;
        QTest::newRow("single zero") << u"1:2:3:0:5:6:7:8"_s << u"1:2:3:0:5:6:7:8"_s;
        QTest::newRow("only zeros") << u"::"_s << u"::"_s;
        QTest::newRow("gap at the end") << u"fd42::"_s << u"fd42::"_s;
        // Not the same as the IPv4 address.
        QTest::newRow("mapped") << u"::ffff:192.0.2.1"_s << u"::ffff:c000:201"_s;
        QTest::newRow("IPv4") << u"10.77.10.53"_s << u"10.77.10.53"_s;
    }

    void givesAnAddressOneSpelling() {
        QFETCH(QString, text);
        QTEST(normalizeAddress(text).value_or(QString()), "spelling");
    }

    void takesNothingElseForAnAddress_data() {
        QTest::addColumn<QString>("text");
        for (const char *text : {"resolver.home", "", "10.77.10.53:53", "[fd00::53]", "fe80::53%3",
                                 " 10.77.10.53", "127.00.0.1", "1.2.3", "+1.2.3.4"})
            QTest::newRow(text) << QString::fromLatin1(text);
    }

    void takesNothingElseForAnAddress() {
        QFETCH(QString, text);
        QVERIFY(!normalizeAddress(text));
    }

    void keepsThePrefixOfACondition() {
        QCOMPARE(normalizeIpv4Cidr(u" 10.4.200.42/26 "), u"10.4.200.0/26"_s);
        QCOMPARE(normalizeIpv4Cidr(u"192.168.122.2/0"), u"0.0.0.0/0"_s);
        QCOMPARE(normalizeIpv4Cidr(u"10.4.200.42/32"), u"10.4.200.42/32"_s);
        for (const auto *text :
             {u"fe80::/64", u"10.4.200.42", u"256.4.200.42/24", u"10.4.200.42/33"})
            QVERIFY(!normalizeIpv4Cidr(text));
    }
};

QTEST_APPLESS_MAIN(IpRangeTest)
#include "tst_ip-range.moc"
