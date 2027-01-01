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
            {[](const auto &newest) { return withBlocker(newest, Blocker::Ads, true); }});
        const auto second = settings.changeDns(
            {[](const auto &newest) { return withBlocker(newest, Blocker::Malware, true); }});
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
            {[](const auto &newest) { return withBlocker(newest, Blocker::Ads, true); }});
        const auto refused = settings.changeObfuscation([](Obfuscation newest) {
            newest.mode = ObfuscationMode::Quic;
            return newest;
        });
        const auto good = settings.setDaita(true);
        QTRY_VERIFY(good.isFinished());
        QVERIFY(!noSettings.result() && !refused.result() && good.result());
        QTRY_VERIFY(app.session.service.settings().tunnelOptions.daita);
    }

    void tellsOnlyAboutDnsThatTheServiceHasTaken() {
        SessionForTests app(u"logged-in"_s);
        auto &settings = app.session.mullvadSettings;
        QStringList told;
        const auto add = [&](const QString &address) {
            return settings.changeDns(
                {[address](const DnsOptions &newest) { return withAddress(newest, address); },
                 [&told](const DnsOptions &before, const DnsOptions &after) {
                     told << before.addresses.join(u',') + u'>' + after.addresses.join(u',');
                 }});
        };
        QTest::ignoreMessage(QtWarningMsg, QRegularExpression(u"Changing DNS failed: .*"_s));
        app.service.failNext(u"SetDnsOptions"_s, u"INTERNAL"_s);
        const auto refused = add(u"9.9.9.9"_s);
        const auto good = add(u"8.8.8.8"_s);
        QTRY_VERIFY(good.isFinished());
        QVERIFY(!refused.result() && good.result());
        QCOMPARE(told, QStringList{u">8.8.8.8"_s});
    }

    void usesTheWayToTheApiThatWasChosenLast() {
        SessionForTests app(u"api-methods"_s);
        auto &settings = app.session.mullvadSettings;
        const auto &methods = app.session.service.settings().accessMethods;
        app.service.takeCalls();
        app.service.holdNext(u"TestApiAccessMethodById"_s);
        const auto first = settings.useAccessMethod(methods.bridges.id);
        QStringList calls;
        QTRY_VERIFY((calls << app.service.takeCalls()).contains(u"TestApiAccessMethodById"_s));
        const auto last = settings.useAccessMethod(methods.custom.first().id);
        QTRY_COMPARE(app.session.service.currentAccessMethod().id, methods.custom.first().id);
        QVERIFY(last.result() && !first.isFinished());
        // The test of the first one ends after that.
        app.service.release(u"TestApiAccessMethodById"_s);
        QTRY_VERIFY(first.isFinished());
        QVERIFY(first.result());
        const auto next = settings.setMtu(1300);
        QTRY_VERIFY(next.isFinished());
        QCOMPARE(app.service.takeCalls().count(u"SetApiAccessMethod"_s), 1);
        QCOMPARE(app.session.service.currentAccessMethod().id, methods.custom.first().id);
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
