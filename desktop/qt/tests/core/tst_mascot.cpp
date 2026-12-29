// SPDX-License-Identifier: GPL-3.0-or-later
#include "mascot.h"

#include <QMetaEnum>
#include <QTest>

using namespace krtek::mascot;

namespace {

QList<Picture> pictures() {
    const auto names = QMetaEnum::fromType<Picture>();
    QList<Picture> all;
    for (int i = 0; i < names.keyCount(); ++i)
        all << static_cast<Picture>(names.value(i));
    return all;
}

State settled(Picture picture) {
    return {picture, picture};
}

const QList frozen{Picture::Frozen, Picture::FrozenWireGuard, Picture::FrozenWireGuardError};

constexpr State connecting{Picture::Disconnected, Picture::Mullvad};

bool isMask(const Mask &mask, qreal start, qreal end) {
    return qAbs(mask.start - start) < 1e-5 && qAbs(mask.end - end) < 1e-5;
}

} // namespace

// The cases of mascot.spec.ts, except for the picture of each state of the connections.
class MascotTest : public QObject {
    Q_OBJECT

private slots:
    void wipesDeadFlowersInAndOutFromAbove() {
        const State off = settled(Picture::Disconnected);
        const State waiting = settled(Picture::WireGuardError);
        QCOMPARE(transition(off, waiting),
                 (Transition{Picture::Disconnected, Picture::WireGuardError, Mode::Once,
                             Direction::TopToBottom, Band::BottomHalf}));
        QCOMPARE(transition(waiting, off),
                 (Transition{Picture::WireGuardError, Picture::Disconnected, Mode::Once,
                             Direction::TopToBottom, Band::BottomHalf}));
    }

    void wipesIntoAndOutOfFrozen() {
        const State blocked = settled(Picture::Frozen);
        const State off = settled(Picture::Disconnected);
        QCOMPARE(transition(settled(Picture::Mullvad), blocked),
                 (Transition{Picture::Mullvad, Picture::Frozen, Mode::Once, Direction::TopToBottom,
                             Band::FullHeight}));
        QCOMPARE(transition(blocked, connecting),
                 (Transition{Picture::Frozen, Picture::Mullvad, Mode::Loop, Direction::BottomToTop,
                             Band::FullHeight}));
        QCOMPARE(transition(blocked, off),
                 (Transition{Picture::Frozen, Picture::Disconnected, Mode::Once,
                             Direction::BottomToTop, Band::FullHeight}));
        QCOMPARE(transition(off, blocked),
                 (Transition{Picture::Disconnected, Picture::Frozen, Mode::Once,
                             Direction::BottomToTop, Band::FullHeight}));
    }

    void finishesARunningWipeToTheRightPicture() {
        const Transition active = transition(settled(Picture::Frozen), connecting);
        const Transition settle = transition(connecting, settled(Picture::Mullvad));
        QCOMPARE(active.band, Band::FullHeight);
        QCOMPARE(settle.band, Band::BottomHalf);
        QVERIFY(shouldKeepWipe(active, settle));
    }

    void restartsForAnotherPictureOrDirection() {
        const Transition active = transition(settled(Picture::Frozen), connecting);
        const Transition retarget =
            transition(connecting, State{Picture::Disconnected, Picture::Both});
        Transition settle = transition(connecting, settled(Picture::Mullvad));
        QCOMPARE(retarget.to, Picture::Both);
        QVERIFY(!shouldKeepWipe(active, retarget));
        settle.direction = Direction::TopToBottom;
        QVERIFY(!shouldKeepWipe(active, settle));
    }

    void wipesTheFullHeightOnlyAcrossFrozen() {
        for (const Picture from : pictures()) {
            for (const Picture to : pictures()) {
                const Transition change = transition(settled(from), settled(to));
                const bool crossesFrozen = frozen.contains(from) != frozen.contains(to);
                QCOMPARE(change.from, from);
                QCOMPARE(change.to, to);
                QCOMPARE(change.mode, Mode::Once);
                QCOMPARE(change.band, crossesFrozen ? Band::FullHeight : Band::BottomHalf);
            }
        }
    }

    void wipesDownWhenAConnectionGoesOrFlowersWilt_data() {
        QTest::addColumn<Picture>("from");
        QTest::addColumn<QList<Picture>>("down");
        const QList wilt{Picture::WireGuardError, Picture::FrozenWireGuardError};
        const auto loseOne =
            wilt + QList{Picture::Disconnected, Picture::Frozen, Picture::MullvadWireGuardError};
        const auto clearError = wilt + QList{Picture::Disconnected, Picture::Frozen};
        auto allButBoth = pictures();
        allButBoth.removeAll(Picture::Both);
        QTest::newRow("disconnected") << Picture::Disconnected << wilt;
        QTest::newRow("wireGuard") << Picture::WireGuard << loseOne;
        QTest::newRow("wireGuardError") << Picture::WireGuardError << clearError;
        QTest::newRow("mullvad") << Picture::Mullvad << loseOne;
        QTest::newRow("both") << Picture::Both << allButBoth;
        QTest::newRow("mullvadWireGuardError")
            << Picture::MullvadWireGuardError << loseOne + QList{Picture::Mullvad};
        QTest::newRow("frozen") << Picture::Frozen << wilt;
        QTest::newRow("frozenWireGuard") << Picture::FrozenWireGuard << loseOne;
        QTest::newRow("frozenWireGuardError") << Picture::FrozenWireGuardError << clearError;
    }
    void wipesDownWhenAConnectionGoesOrFlowersWilt() {
        QFETCH(Picture, from);
        QFETCH(QList<Picture>, down);
        for (const Picture to : pictures())
            QCOMPARE(wipeDirection(from, to),
                     down.contains(to) ? Direction::TopToBottom : Direction::BottomToTop);
    }

    void loopsWhileConnectingAndFinishesOnce() {
        const State pending{Picture::WireGuard, Picture::Both};
        Transition expected{Picture::WireGuard, Picture::Both, Mode::Loop, Direction::BottomToTop,
                            Band::BottomHalf};
        QCOMPARE(transition(settled(Picture::WireGuard), pending), expected);
        expected.mode = Mode::Once;
        QCOMPARE(transition(pending, settled(Picture::Both)), expected);
    }

    void startsFromWhatIsEstablishedOnReconnectOrAChangedTarget() {
        const State pending{Picture::Mullvad, Picture::Both};
        const Transition expected{Picture::Mullvad, Picture::Both, Mode::Loop,
                                  Direction::BottomToTop, Band::BottomHalf};
        QCOMPARE(transition(settled(Picture::Both), pending), expected);
        QCOMPARE(transition(State{Picture::Disconnected, Picture::Both}, pending), expected);
    }

    void showsWhatIsThereWhenConnectingIsCancelled() {
        const Transition change =
            transition(State{Picture::Mullvad, Picture::Both}, settled(Picture::Mullvad));
        QCOMPARE(change.from, Picture::Mullvad);
        QCOMPARE(change.to, Picture::Mullvad);
        QCOMPARE(change.mode, Mode::Once);
    }

    void movesTheSoftEdgeOverTheWholeBand() {
        constexpr auto up = Direction::BottomToTop;
        constexpr auto down = Direction::TopToBottom;
        QVERIFY(isMask(revealMask(0, up, Band::FullHeight), 1, 1.16));
        QVERIFY(isMask(revealMask(0.5, up, Band::FullHeight), 0.42, 0.58));
        QVERIFY(isMask(revealMask(1, up, Band::FullHeight), -0.16, 0));
        QVERIFY(isMask(revealMask(0, down, Band::FullHeight), -0.16, 0));
        QVERIFY(isMask(revealMask(1, down, Band::FullHeight), 1, 1.16));
        QVERIFY(isMask(revealMask(0, up, Band::BottomHalf), 1, 1.08));
        QVERIFY(isMask(revealMask(0.5, up, Band::BottomHalf), 0.71, 0.79));
        QVERIFY(isMask(revealMask(1, down, Band::BottomHalf), 1, 1.08));
        QVERIFY(isMask(revealMask(-1, up, Band::FullHeight), 1, 1.16));
        QVERIFY(isMask(revealMask(2, up, Band::FullHeight), -0.16, 0));
    }

    void showsTheNewPictureBehindTheEdgeAndOnlyInTheBand() {
        const auto up = [](qreal height) {
            return revealedAt(height, 0.5, Direction::BottomToTop, Band::BottomHalf);
        };
        QCOMPARE(up(0.4), 0.0);
        QCOMPARE(up(0.7), 0.0);
        QCOMPARE(up(0.75), 0.5);
        QCOMPARE(up(0.8), 1.0);
        const auto down = [](qreal height) {
            return revealedAt(height, 0.5, Direction::TopToBottom, Band::BottomHalf);
        };
        QCOMPARE(down(0.4), 0.0);
        QCOMPARE(down(0.7), 1.0);
        QCOMPARE(down(0.75), 0.5);
        QCOMPARE(down(0.8), 0.0);
    }

    void startsOverAsLongAsItConnects() {
        Wipe wipe;
        QVERIFY(wipe.isFinished());
        wipe.show(connecting, false);
        wipe.advance(wipeDuration / 2);
        QCOMPARE(wipe.progress(), 0.5);
        wipe.advance(wipeDuration);
        QCOMPARE(wipe.progress(), 0.0);
        // Connected: what has begun goes to its end.
        wipe.advance(wipeDuration / 4);
        wipe.show(settled(Picture::Mullvad), false);
        QCOMPARE(wipe.progress(), 0.25);
        wipe.advance(wipeDuration);
        QVERIFY(wipe.isFinished());
        QCOMPARE(wipe.current().to, Picture::Mullvad);
    }

    void standsStillWithReducedMotion() {
        Wipe wipe;
        wipe.show(connecting, true);
        QVERIFY(wipe.isFinished());
        QCOMPARE(wipe.current().to, Picture::Mullvad);
        // Also when a wipe has begun that leads to the right picture.
        Wipe begun;
        begun.show(connecting, false);
        begun.advance(wipeDuration / 2);
        begun.show(settled(Picture::Mullvad), true);
        QVERIFY(begun.isFinished());
        QCOMPARE(begun.current().to, Picture::Mullvad);
    }

    void hasAFileForEachPicture() {
        QCOMPARE(fileName(Picture::Disconnected), "disconnected");
        QCOMPARE(fileName(Picture::Both), "both");
        QCOMPARE(fileName(Picture::FrozenWireGuardError), "frozen-wireguard-error");
    }
};

QTEST_GUILESS_MAIN(MascotTest)
#include "tst_mascot.moc"
