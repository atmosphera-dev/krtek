// SPDX-License-Identifier: GPL-3.0-or-later
// The changes of Mullvad's settings (F-134).
#include "session-for-tests.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::settings;

class MullvadSettingsTest : public QObject {
    Q_OBJECT

private slots:
    void makesEachChangeOnTheOneBefore() {
        SessionForTests app(u"logged-in"_s);
        auto &settings = app.session.mullvadSettings;
        app.service.takeCalls();
        app.service.holdNext(u"SetDnsOptions"_s);
        const auto first = settings.changeDns(
            [](const auto &newest) { return withBlocker(newest, Blocker::Ads, true); });
        const auto second = settings.changeDns(
            [](const auto &newest) { return withBlocker(newest, Blocker::Malware, true); });
        const auto third = settings.setMtu(1300);
        QStringList calls;
        QTRY_VERIFY((calls << app.service.takeCalls()).contains(u"SetDnsOptions"_s));
        QCOMPARE(calls.count(u"GetSettings"_s), 1);
        QVERIFY(!calls.contains(u"SetWireguardMtu"_s));
        QVERIFY(!first.isFinished());
        app.service.release(u"SetDnsOptions"_s);
        QTRY_VERIFY(third.isFinished());
        QVERIFY(first.result() && second.result() && third.result());
        const auto &options = app.session.service.settings().tunnelOptions;
        QTRY_COMPARE(options.mtu, 1300u);
        QVERIFY(options.dns.blockAds && options.dns.blockMalware);
    }

    void goesOnAfterAFailure() {
        SessionForTests app(u"logged-in"_s);
        auto &settings = app.session.mullvadSettings;
        QTest::ignoreMessage(QtWarningMsg, QRegularExpression(u"Changing DNS failed: .*"_s));
        QTest::ignoreMessage(QtWarningMsg,
                             QRegularExpression(u"Changing anti-censorship failed: .*"_s));
        app.service.failNext(u"GetSettings"_s, u"INTERNAL"_s);
        app.service.failNext(u"SetObfuscationSettings"_s, u"INTERNAL"_s);
        const auto noSettings = settings.changeDns(
            [](const auto &newest) { return withBlocker(newest, Blocker::Ads, true); });
        const auto refused = settings.changeObfuscation([](Obfuscation newest) {
            newest.mode = ObfuscationMode::Quic;
            return newest;
        });
        const auto good = settings.setDaita(true);
        QTRY_VERIFY(good.isFinished());
        QVERIFY(!noSettings.result() && !refused.result() && good.result());
        QTRY_VERIFY(app.session.service.settings().tunnelOptions.daita);
    }

    void keepsTheRestOfTheServerChoice() {
        SessionForTests app(u"multihop"_s);
        const auto before = std::get<RelayChoice>(app.session.service.settings().relay);
        app.session.mullvadSettings.changeRelays([](RelayChoice newest) {
            newest.ipVersion = relays::IpVersion::V6;
            return newest;
        });
        auto expected = before;
        expected.ipVersion = relays::IpVersion::V6;
        QTRY_COMPARE(app.session.service.settings().relay, RelaySettings(expected));
    }
};

QTEST_GUILESS_MAIN(MullvadSettingsTest)
#include "tst_mullvad-settings.moc"
