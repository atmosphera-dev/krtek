// SPDX-License-Identifier: GPL-3.0-or-later
#include "home/frame.h"

#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek;
using namespace krtek::home;

namespace {

const Catalog catalog;
const tunnel::Location place{.country = u"Sweden"_s, .city = u"Malmo"_s};

} // namespace

class FrameTest : public QObject {
    Q_OBJECT

private slots:
    void saysNothingUntilTheServiceHasAnswered() {
        const auto shown = hero({.mullvad = Status::Connected}, place, catalog);
        QCOMPARE(shown, Hero());
        QCOMPARE(shown.established, mascot::Picture::Disconnected);
    }

    void namesTheConnectionOrThePlace() {
        auto shown = hero({.known = true}, place, catalog);
        QCOMPARE(shown.headline, u"Disconnected"_s);
        QCOMPARE(shown.line, u"Sweden, Malmo"_s);
        QVERIFY(!shown.isLong);
        shown = hero({.known = true, .mullvad = Status::Connected, .wireGuard = Status::Connected},
                     place, catalog);
        QCOMPARE(shown.line, u"Mullvad + WireGuard"_s);
        QCOMPARE(shown.tone, Tone::Positive);
        QCOMPARE(shown.established, mascot::Picture::Both);
        shown = hero({.known = true, .wireGuard = Status::WaitingForNetwork}, place, catalog);
        QCOMPARE(shown.headline, u"Waiting for network"_s);
        QVERIFY(shown.isLong);
    }

    void showsTheAccount() {
        const auto now = QDateTime::currentDateTimeUtc();
        AccountInput input{.hasService = true,
                           .access = Access::Ready,
                           .deviceName = u"happy mole"_s,
                           .expiry = now.addDays(289).addSecs(60),
                           .now = now};
        auto pill = accountPill(input, catalog);
        QCOMPARE(pill.deviceName, u"Happy Mole"_s);
        QCOMPARE(pill.timeLeft, u"289 days left"_s);
        QCOMPARE(pill.description, u"Happy Mole 289 days left"_s);
        QVERIFY(pill.enabled && !pill.showsLogIn && !pill.outOfTime);
        input.expiry.reset();
        QCOMPARE(accountPill(input, catalog).timeLeft, QString());
        input.access = Access::OutOfTime;
        pill = accountPill(input, catalog);
        QCOMPARE(pill.timeLeft, u"Out of time"_s);
        QVERIFY(pill.outOfTime);
        for (const auto access : {Access::LoggedOut, Access::DeviceRemoved}) {
            input.access = access;
            pill = accountPill(input, catalog);
            QVERIFY(pill.showsLogIn);
            QCOMPARE(pill.name, u"Log in"_s);
            QCOMPARE(pill.deviceName, QString());
        }
        QVERIFY(!accountPill({}, catalog).enabled);
    }
};

QTEST_APPLESS_MAIN(FrameTest)
#include "tst_frame.moc"
