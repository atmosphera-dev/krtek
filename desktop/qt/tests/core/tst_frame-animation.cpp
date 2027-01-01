// SPDX-License-Identifier: GPL-3.0-or-later
// From test/unit/keyframe-animation.spec.ts.
#include "desktop/frame-animation.h"

#include <QSignalSpy>
#include <QTest>

#include <utility>

using namespace std::chrono_literals;
using krtek::desktop::FrameAnimation;

class FrameAnimationTest : public QObject {
    Q_OBJECT

private slots:
    void plays_data() {
        QTest::addColumn<int>("start");
        QTest::addColumn<int>("end");
        QTest::addColumn<QList<int>>("frames");
        QTest::newRow("forwards") << 0 << 4 << QList{0, 1, 2, 3, 4};
        QTest::newRow("one frame") << 3 << 3 << QList{3};
        QTest::newRow("a part") << 2 << 4 << QList{2, 3, 4};
        QTest::newRow("a part backwards") << 4 << 2 << QList{4, 3, 2};
        QTest::newRow("backwards") << 4 << 0 << QList{4, 3, 2, 1, 0};
    }
    void plays() {
        QFETCH(int, start);
        QFETCH(int, end);
        QFETCH(QList<int>, frames);
        FrameAnimation animation(1ms);
        const QList<int> seen = framesOf(animation, [&] { animation.play(start, end); });
        QCOMPARE(seen, frames);
        QCOMPARE(animation.frame(), end);
    }

    void beginsWithThePresentFrame() {
        FrameAnimation animation(1ms);
        QCOMPARE(framesOf(animation, [&] { animation.play(4); }), (QList{0, 1, 2, 3, 4}));
        QCOMPARE(framesOf(animation, [&] { animation.play(2); }), (QList{4, 3, 2}));
        QCOMPARE(framesOf(animation, [&] { animation.play(1); }), (QList{2, 1}));
    }

    // Mullvad has connected before the lock was closed.
    void turnsAroundOnTheWay() {
        FrameAnimation animation(1ms);
        bool hasTurned = false;
        connect(&animation, &FrameAnimation::frameShown, this, [&](int frame) {
            if (frame == 3 && !std::exchange(hasTurned, true))
                QMetaObject::invokeMethod(
                    &animation, [&] { animation.play(1); }, Qt::QueuedConnection);
        });
        QCOMPARE(framesOf(animation, [&] { animation.play(0, 9); }), (QList{0, 1, 2, 3, 3, 2, 1}));
    }

private:
    template <typename Play>
    static QList<int> framesOf(FrameAnimation &animation, const Play &play) {
        QList<int> frames;
        QSignalSpy finished(&animation, &FrameAnimation::finished);
        const auto connection = connect(&animation, &FrameAnimation::frameShown, &animation,
                                        [&frames](int frame) { frames << frame; });
        play();
        if (!finished.wait())
            qFatal("The animation never ends");
        disconnect(connection);
        return frames;
    }
};

QTEST_GUILESS_MAIN(FrameAnimationTest)
#include "tst_frame-animation.moc"
