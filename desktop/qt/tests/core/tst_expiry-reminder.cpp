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

private:
    const QDateTime m_now = QDateTime::fromString(u"2026-12-28T12:00:00Z"_s, Qt::ISODate);
};

QTEST_GUILESS_MAIN(ExpiryReminderTest)
#include "tst_expiry-reminder.moc"
