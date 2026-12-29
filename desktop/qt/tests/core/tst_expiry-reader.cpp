// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/account-data-cache.spec.ts and system-time-monitor.spec.ts.
#include "account/clock-watch.h"
#include "account/expiry-reader.h"

#include <QPromise>
#include <QSignalSpy>
#include <QTest>
#include <QTimeZone>

using namespace std::chrono_literals;
using namespace Qt::StringLiterals;
using namespace krtek::account;
using krtek::Result;

namespace {

const QString number = u"9876543210"_s;
const QDateTime start(QDate(2025, 1, 1), QTime(12, 0), QTimeZone::UTC);
const QDateTime farAway = start.addYears(10);

using Answer = Result<QDateTime, AccountDataError>;

// Mullvad, with a clock that only moves when a test says so. Each question waits for `answer`.
struct Mullvad {
    QDateTime now = start;
    QStringList asked;
    QList<std::shared_ptr<QPromise<Answer>>> open;
    QList<std::optional<QDateTime>> changes;
    ExpiryReader reader{[this](const QString &account) {
                            asked << account;
                            open << std::make_shared<QPromise<Answer>>();
                            open.last()->start();
                            return open.last()->future();
                        },
                        [this] { return now; }};

    Mullvad() {
        QObject::connect(&reader, &ExpiryReader::changed, &reader,
                         [this](const auto &expiry) { changes << expiry; });
    }

    void answer(const Answer &answer) {
        const auto promise = open.takeFirst();
        promise->addResult(answer);
        promise->finish();
        QCoreApplication::processEvents();
    }
    // Reads it and starts to count.
    void readAt(const QDateTime &expiry) {
        reader.read(number);
        answer(expiry);
        asked.clear();
        changes.clear();
    }
};

} // namespace

class ExpiryReaderTest : public QObject {
    Q_OBJECT

private slots:
    void tellsWhatItHasRead() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked, QStringList{number});
        mullvad.answer(farAway);
        QCOMPARE(mullvad.changes.last(), farAway);
        QVERIFY(!mullvad.reader.nextRead());
    }

    void asksOnlyOnceAtATime() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked.size(), 1);
    }

    void believesItForAMinute() {
        Mullvad mullvad;
        mullvad.readAt(farAway);
        mullvad.now = start.addSecs(59);
        mullvad.reader.read(number);
        QVERIFY(mullvad.asked.isEmpty());
        mullvad.now = start.addSecs(60);
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked.size(), 1);
    }

    void believesForTenSecondsThatTheTimeIsOver() {
        Mullvad mullvad;
        mullvad.readAt(start.addDays(-1));
        mullvad.now = start.addSecs(9);
        mullvad.reader.read(number);
        QVERIFY(mullvad.asked.isEmpty());
        mullvad.now = start.addSecs(10);
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked.size(), 1);
    }

    // The clock was wrong and has been set right.
    void doesNotBelieveItForAYear() {
        Mullvad mullvad;
        mullvad.readAt(farAway);
        mullvad.now = start.addYears(-1);
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked.size(), 1);
    }

    void waitsLongerAfterEachFailure() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        mullvad.answer(AccountDataError::Communication);
        QVERIFY(mullvad.changes == QList{std::optional<QDateTime>()});
        QCOMPARE(mullvad.reader.nextRead(), 8s);
        // Asked for by the user, which is not one more failure.
        for (int i = 0; i < 3; ++i) {
            mullvad.reader.read(number);
            QVERIFY(!mullvad.reader.nextRead());
            mullvad.answer(AccountDataError::Communication);
            QCOMPARE(mullvad.reader.nextRead(), 8s);
        }
    }

    void doublesTheTimeUpToHalfAnHour() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        QList<std::chrono::seconds> waits;
        for (int i = 0; i < 11; ++i) {
            mullvad.answer(AccountDataError::Communication);
            waits << std::chrono::duration_cast<std::chrono::seconds>(*mullvad.reader.nextRead());
            // As if the time had passed.
            auto *timer = mullvad.reader.findChild<QTimer *>();
            timer->start(0);
            QTRY_COMPARE(mullvad.asked.size(), i + 2);
        }
        QCOMPARE(waits, (QList<std::chrono::seconds>{8s, 16s, 32s, 64s, 128s, 256s, 512s, 1024s,
                                                     2048s, 2048s, 2048s}));
        mullvad.answer(farAway);
        QVERIFY(!mullvad.reader.nextRead());
    }

    void doesNotAskAgainForAnAccountThatDoesNotExist() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        mullvad.answer(AccountDataError::InvalidAccount);
        QVERIFY(!mullvad.reader.nextRead());
    }

    void readsAgainAMinuteBeforeTheEnd() {
        Mullvad mullvad;
        mullvad.readAt(start.addSecs(180));
        QCOMPARE(mullvad.reader.nextRead(), 120s);
        Mullvad later;
        later.readAt(start.addDays(4));
        QVERIFY(!later.reader.nextRead());
        Mullvad tooLate;
        tooLate.readAt(start.addSecs(59));
        QVERIFY(!tooLate.reader.nextRead());
    }

    void startsOverWithAnotherAccount() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        mullvad.reader.read(u"1231231231"_s);
        QCOMPARE(mullvad.asked, (QStringList{number, u"1231231231"_s}));
        mullvad.answer(farAway);
        QVERIFY(!mullvad.changes.last());
        mullvad.answer(start.addDays(9));
        QCOMPARE(mullvad.changes.last(), start.addDays(9));
    }

    void anAnswerAfterForgettingDoesNotCount() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        mullvad.reader.forget();
        mullvad.answer(farAway);
        QVERIFY(!mullvad.changes.last());
        // The same account later.
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked.size(), 2);
    }

    void takesWhatAVoucherHasAdded() {
        Mullvad mullvad;
        mullvad.readAt(start.addDays(-1));
        mullvad.reader.take(farAway);
        QCOMPARE(mullvad.changes.last(), farAway);
        mullvad.now = start.addSecs(30);
        mullvad.reader.read(number);
        QVERIFY(mullvad.asked.isEmpty());
    }

    // What was asked before the voucher doesn't know about it.
    void aVoucherIsNewerThanAnAnswerOnItsWay() {
        Mullvad mullvad;
        mullvad.reader.read(number);
        mullvad.reader.take(farAway);
        mullvad.answer(start.addDays(-1));
        QCOMPARE(mullvad.changes.last(), farAway);
        // It is asked again when it is old.
        mullvad.now = start.addSecs(60);
        mullvad.reader.read(number);
        QCOMPARE(mullvad.asked.size(), 2);
    }

    void noticesThatTheClockWasChanged() {
        QVERIFY(!hasClockJumped(start, start.addMSecs(1000), 1000ms));
        QVERIFY(!hasClockJumped(start, start.addMSecs(1500), 1000ms));
        QVERIFY(hasClockJumped(start, start.addMSecs(1501), 1000ms));
        QVERIFY(hasClockJumped(start, start.addMSecs(499), 1000ms));
        QVERIFY(hasClockJumped(start, start.addDays(-1), 1000ms));
        // A busy computer is late, but its clock is right.
        QVERIFY(!hasClockJumped(start, start.addSecs(5), 5000ms));

        qint64 wrongBy = 0;
        ClockWatch watch([&wrongBy] { return QDateTime::currentDateTimeUtc().addSecs(wrongBy); });
        const QSignalSpy jumps(&watch, &ClockWatch::jumped);
        wrongBy = 24 * 3600;
        QTRY_COMPARE(jumps.size(), 1);
        wrongBy = 0;
        QTRY_COMPARE(jumps.size(), 2);
    }
};

QTEST_GUILESS_MAIN(ExpiryReaderTest)
#include "tst_expiry-reader.moc"
