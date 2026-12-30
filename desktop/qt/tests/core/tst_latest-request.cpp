// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/latest-request.spec.ts. What the state looks like meanwhile is in tst_tunnel-prediction.cpp.
#include "home/latest-request.h"

#include <QPromise>
#include <QTest>

using namespace std::chrono_literals;
using namespace krtek;
using home::LatestRequest;

namespace {

// Seven attempts fit into the time, as with 0.5 to 2 seconds in ten.
const LatestRequest::Times quick{.pause = GrowingPause(5ms, 20ms), .limit = 100ms};

struct Sender {
    LatestRequest::Attempt attempt() {
        return [this] {
            const bool works = answers.isEmpty() ? otherwise : answers.takeFirst();
            ++sent;
            return QtFuture::makeReadyValueFuture(works);
        };
    }
    QList<bool> answers{};
    bool otherwise = false;
    int sent = 0;
};

} // namespace

class LatestRequestTest : public QObject {
    Q_OBJECT

private slots:
    void reportsNoFailureThatDidNotLast() {
        LatestRequest requests(quick);
        Sender sender{.answers = {false}, .otherwise = true};
        const auto result = requests.send(sender.attempt());
        QTRY_VERIFY(result.isFinished());
        QVERIFY(result.result());
        QCOMPARE(sender.sent, 2);
    }

    void reportsThatItNeverWorked() {
        LatestRequest requests(quick);
        Sender sender;
        const auto result = requests.send(sender.attempt());
        QCOMPARE(sender.sent, 1);
        QTRY_VERIFY(result.isFinished());
        QVERIFY(!result.result());
        QCOMPARE_GT(sender.sent, 1);
        // And then it is over.
        const int sent = sender.sent;
        QTest::qWait(60);
        QCOMPARE(sender.sent, sent);
    }

    void reportsAServiceThatNeverAnswers() {
        LatestRequest requests(quick);
        QPromise<bool> never;
        never.start();
        int sent = 0;
        const auto result = requests.send([&] {
            ++sent;
            return never.future();
        });
        QTRY_VERIFY(result.isFinished());
        QVERIFY(!result.result());
        QCOMPARE(sent, 1);
    }

    // Otherwise "connect" could come after a "disconnect" from the tray.
    void sendsNothingAgainAfterSomethingNewer() {
        LatestRequest requests(quick);
        Sender connecting;
        Sender disconnecting{.otherwise = true};
        const auto first = requests.send(connecting.attempt());
        const auto second = requests.send(disconnecting.attempt());
        QVERIFY(first.isFinished() && first.result());
        QTRY_VERIFY(second.isFinished());
        QVERIFY(second.result());
        QTest::qWait(60);
        QCOMPARE(connecting.sent, 1);
        QCOMPARE(disconnecting.sent, 1);

        const auto third = requests.send(connecting.attempt());
        requests.replace();
        QVERIFY(third.isFinished() && third.result());
        QTest::qWait(60);
        QCOMPARE(connecting.sent, 2);
    }

    void sendsNothingThatIsNotAllowedAnyMore() {
        LatestRequest requests(quick);
        Sender sender;
        bool isLoggedIn = true;
        const auto result = requests.send(sender.attempt(), [&isLoggedIn] { return isLoggedIn; });
        isLoggedIn = false;
        QTRY_VERIFY(result.isFinished());
        QVERIFY(result.result());
        QCOMPARE(sender.sent, 1);
    }
};

QTEST_GUILESS_MAIN(LatestRequestTest)
#include "tst_latest-request.moc"
