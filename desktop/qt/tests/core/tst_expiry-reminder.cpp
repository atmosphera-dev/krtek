// SPDX-License-Identifier: GPL-3.0-or-later
#include "desktop/expiry-reminder.h"

#include <QTest>

using namespace Qt::StringLiterals;
using krtek::desktop::ExpiryReminder;
using enum krtek::desktop::ExpiryReminder::News;

class ExpiryReminderTest : public QObject {
    Q_OBJECT

private slots:
    void remindsTwiceADay() {
        ExpiryReminder reminder;
        const auto expiry = m_now.addDays(3);
        QCOMPARE(reminder.look(expiry, m_now.addSecs(-1), true), AllGood);
        QCOMPARE(reminder.look(expiry, m_now, true), SoonOver);
        QCOMPARE(reminder.look(expiry, m_now.addSecs(3600), true), Nothing);
        QCOMPARE(reminder.look(expiry, m_now.addSecs(12 * 3600 - 1), true), Nothing);
        QCOMPARE(reminder.look(expiry, m_now.addSecs(12 * 3600), false), SoonOver);
        // Somebody has set the clock back.
        QCOMPARE(reminder.look(expiry, m_now, true), SoonOver);
    }

    void beginsAgainAfterMoreTimeOrAnotherAccount() {
        ExpiryReminder reminder;
        const auto soon = m_now.addDays(1);
        QCOMPARE(reminder.look(soon, m_now, true), SoonOver);
        QCOMPARE(reminder.look(m_now.addDays(30), m_now, true), AllGood);
        QCOMPARE(reminder.look(soon, m_now, true), SoonOver);
        QCOMPARE(reminder.look(soon, m_now, true), Nothing);
        reminder.forget();
        QCOMPARE(reminder.look(soon, m_now, true), SoonOver);
    }

    // Otherwise the tunnel has an error that says so.
    void saysThatItIsOverWhileMullvadIsOff() {
        ExpiryReminder reminder;
        const auto past = m_now.addSecs(-1);
        QCOMPARE(reminder.look(past, m_now, true), Over);
        QCOMPARE(reminder.look(past, m_now, false), AllGood);
        QCOMPARE(reminder.look({}, m_now, true), Nothing);
    }

    void saysWhenItIsDue() {
        using namespace std::chrono_literals;
        ExpiryReminder reminder;
        QCOMPARE(reminder.nextLook({}, m_now), std::nullopt);
        QCOMPARE(reminder.nextLook(m_now.addSecs(-1), m_now), std::nullopt);
        const auto expiry = m_now.addDays(4);
        QCOMPARE(reminder.nextLook(expiry, m_now), 24h);
        const auto first = m_now.addDays(1);
        QCOMPARE(reminder.nextLook(expiry, first), 0ms);
        QCOMPARE(reminder.look(expiry, first, true), SoonOver);
        QCOMPARE(reminder.nextLook(expiry, first), 12h);
        QCOMPARE(reminder.nextLook(expiry, first.addSecs(3600)), 11h);
        // The computer has slept for longer.
        QCOMPARE(reminder.nextLook(expiry, first.addSecs(13 * 3600)), 0ms);
    }

private:
    const QDateTime m_now = QDateTime::fromString(u"2026-12-28T12:00:00Z"_s, Qt::ISODate);
};

QTEST_GUILESS_MAIN(ExpiryReminderTest)
#include "tst_expiry-reminder.moc"
