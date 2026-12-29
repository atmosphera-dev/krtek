// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/tunnel-state.spec.ts.
#include "home/tunnel-prediction.h"

#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;
using namespace krtek::home;
using namespace krtek::tunnel;

class TunnelPredictionTest : public QObject {
    Q_OBJECT

private slots:
    void showsEveryRealState() {
        TunnelPrediction prediction;
        const QSignalSpy changed(&prediction, &TunnelPrediction::changed);
        for (const auto phase : {Phase::Disconnecting, Phase::Connecting, Phase::Error,
                                 Phase::Disconnected, Phase::Connected}) {
            prediction.take({.phase = phase});
            QCOMPARE(prediction.state().phase, phase);
        }
        QCOMPARE(changed.size(), 5);
    }

    void anyRealStateTakesThePlaceOfAPrediction() {
        TunnelPrediction prediction(nullptr, std::chrono::milliseconds(1));
        prediction.take({.phase = Phase::Error});
        prediction.expectDisconnecting();
        QCOMPARE(prediction.state().phase, Phase::Disconnecting);
        prediction.take({.phase = Phase::Disconnected});
        const QSignalSpy changed(&prediction, &TunnelPrediction::changed);
        QTest::qWait(20);
        QCOMPARE(prediction.state().phase, Phase::Disconnected);
        QCOMPARE(changed.size(), 0);
    }

    void goesBackWhenNothingComes() {
        TunnelPrediction prediction(nullptr, std::chrono::milliseconds(1));
        prediction.take({.phase = Phase::Disconnected});
        prediction.expectConnecting();
        QCOMPARE(prediction.state().phase, Phase::Connecting);
        QTRY_COMPARE(prediction.state().phase, Phase::Disconnected);
    }

    void goesBackToARealStateAfterTwoClicks() {
        TunnelPrediction prediction(nullptr, std::chrono::milliseconds(1));
        prediction.take({.phase = Phase::Connected});
        prediction.expectDisconnecting();
        prediction.expectConnecting();
        QCOMPARE(prediction.state().phase, Phase::Connecting);
        QTRY_COMPARE(prediction.state().phase, Phase::Connected);
    }

    void expectsNothingWithoutTheService() {
        TunnelPrediction prediction(nullptr, std::chrono::milliseconds(1));
        prediction.expectConnecting();
        prediction.forget();
        QTest::qWait(20);
        QCOMPARE(prediction.state().phase, Phase::Connecting);
    }

    void aReconnectLooksLikeConnecting() {
        TunnelPrediction prediction;
        prediction.take(
            {.phase = Phase::Disconnecting, .afterDisconnect = AfterDisconnect::Reconnect});
        QCOMPARE(prediction.state(), State{.phase = Phase::Connecting});
    }

    void ignoresAStateItDoesNotKnow() {
        TunnelPrediction prediction;
        prediction.take({.phase = Phase::Connected});
        prediction.take({});
        QCOMPARE(prediction.state().phase, Phase::Connected);
    }

    void remembersWhereTheComputerIs() {
        const Location home{.country = u"Sweden"_s};
        TunnelPrediction prediction;
        prediction.take({.phase = Phase::Disconnected, .location = home});
        prediction.take({.phase = Phase::Connected});
        prediction.expectDisconnecting();
        QCOMPARE(prediction.state().location, home);
        prediction.take({.phase = Phase::Disconnecting});
        QCOMPARE(prediction.state().location, home);
        prediction.take({.phase = Phase::Disconnected});
        QCOMPARE(prediction.state().location, home);
    }

    void allowsWhatMakesSense() {
        const auto allowed = [](auto may) {
            QList<Phase> phases;
            for (const auto phase : {Phase::Disconnected, Phase::Connecting, Phase::Connected,
                                     Phase::Disconnecting, Phase::Error}) {
                if (may(phase))
                    phases << phase;
            }
            return phases;
        };
        QCOMPARE(allowed([](Phase phase) { return canConnect(true, true, phase); }),
                 (QList{Phase::Disconnected, Phase::Disconnecting, Phase::Error}));
        QCOMPARE(allowed([](Phase phase) { return canReconnect(true, true, phase); }),
                 (QList{Phase::Connecting, Phase::Connected, Phase::Error}));
        QCOMPARE(allowed([](Phase phase) { return canDisconnect(true, phase); }),
                 (QList{Phase::Connecting, Phase::Connected, Phase::Error}));
        QVERIFY(!canConnect(true, false, Phase::Disconnected));
        QVERIFY(!canConnect(false, true, Phase::Disconnected));
        QVERIFY(!canReconnect(true, false, Phase::Connected));
        QVERIFY(!canDisconnect(false, Phase::Connected));
    }
};

QTEST_GUILESS_MAIN(TunnelPredictionTest)
#include "tst_tunnel-prediction.moc"
