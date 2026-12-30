// SPDX-License-Identifier: GPL-3.0-or-later
#include "icon.h"
#include "illustration.h"
#include "mascot-item.h"
#include "soft-shadow.h"

#include <QQuickWindow>
#include <QSGImageNode>
#include <QSignalSpy>
#include <QTest>

#include <memory>

using namespace Qt::StringLiterals;
using namespace krtek;
using mascot::Picture;

namespace {

constexpr QSize mascotSize{296, 216};

// The mole as it is with this picture and without a wipe.
QImage still(Picture picture) {
    ui::Mascot item;
    item.setReducedMotion(true);
    item.setEstablished(picture);
    item.setDestination(picture);
    item.setSize(mascotSize);
    QQuickWindow window;
    item.setParentItem(window.contentItem());
    item.ensurePolished();
    const QImage image = item.draw(mascotSize, 1);
    item.setParentItem(nullptr);
    return image;
}

// Shows what an icon gives to the graphics card.
class IconForScene : public ui::Icon {
public:
    using ui::Icon::updatePaintNode;
};

// Counts how often the timers of an item fire.
class TimerEvents : public QObject {
public:
    explicit TimerEvents(QObject &item) { item.installEventFilter(this); }
    int count = 0;

protected:
    bool eventFilter(QObject *, QEvent *event) override {
        count += event->type() == QEvent::Timer ? 1 : 0;
        return false;
    }
};

} // namespace

class DrawnItemsTest : public QObject {
    Q_OBJECT

private slots:
    void anIconHasTheColorItIsGiven() {
        ui::Icon icon;
        icon.setGlyph(u"check"_s);
        icon.setColor(QColor(243, 193, 46));
        const QImage image = icon.draw({48, 48}, 2);
        int filled = 0;
        for (int y = 0; y < image.height(); ++y) {
            for (int x = 0; x < image.width(); ++x) {
                const QColor color = image.pixelColor(x, y);
                if (color.alpha() == 255) {
                    ++filled;
                    QCOMPARE(color, QColor(243, 193, 46));
                }
            }
        }
        QVERIFY(filled > 100);
        QCOMPARE(image.pixelColor(0, 0).alpha(), 0);
    }

    void anIconWithAMaskIsNotDimmed() {
        krtek::ui::Icon icon;
        icon.setGlyph(u"icon-info-circle"_s);
        icon.setColor(Qt::white);
        // In the filled part, beside the letter.
        QCOMPARE(icon.draw({24, 24}, 1).pixelColor(5, 12), QColor(Qt::white));
    }

    // The tests draw without a graphics card, where nothing gets blurred. So this is about the numbers.
    void eachPixelOfAPictureIsOneOfTheScreen() {
        for (const qreal scale : {1.0, 1.25, 1.5, 1.75, 2.0}) {
            for (const qreal size : {18.0, 24.0}) {
                const QSize pixels = (QSizeF(size, size) * scale).toSize();
                const QRectF rect = ui::rectOnScreenPixels(pixels, scale);
                QCOMPARE(rect.size() * scale, pixels.toSizeF());
                // Half a pixel off, the middle of a pixel of the screen is not on the edge of two of the picture.
                const qreal middle = 10 - (9.5 + rect.x() * scale);
                QVERIFY(middle > 0.4 && middle < 0.495);
            }
        }
    }

    void onlyAnIconThatTurnsIsBlurred() {
        QQuickWindow window;
        IconForScene icon;
        icon.setGlyph(u"check"_s);
        icon.setSize({24, 24});
        icon.setParentItem(window.contentItem());
        window.show();
        QVERIFY(!window.grabWindow().isNull());
        const std::unique_ptr<QSGNode> node(icon.updatePaintNode(nullptr, nullptr));
        const auto *image = static_cast<QSGImageNode *>(node.get());
        QVERIFY(image);
        QCOMPARE(image->filtering(), QSGTexture::Nearest);
        QCOMPARE(image->rect(), ui::rectOnScreenPixels({24, 24}, 1));
        icon.setSmooth(true);
        QCOMPARE(icon.updatePaintNode(node.get(), nullptr), node.get());
        QCOMPARE(image->filtering(), QSGTexture::Linear);
        QCOMPARE(image->rect(), icon.boundingRect());
    }

    void aPictureHasRoundCorners() {
        for (const auto &name : {u"daita-off"_s, u"daita-on"_s, u"multihop"_s}) {
            krtek::ui::Illustration picture;
            picture.setName(name);
            QCOMPARE(QSizeF(picture.implicitWidth(), picture.implicitHeight()), QSizeF(288, 90));
            const auto image = picture.draw({576, 180}, 2);
            QCOMPARE(image.pixelColor(0, 0).alpha(), 0);
            QCOMPARE(image.pixelColor(575, 179).alpha(), 0);
            QCOMPARE(image.pixelColor(288, 2).alpha(), 255);
        }
        QTest::ignoreMessage(QtWarningMsg, "There is no picture \"nothing\"");
        krtek::ui::Illustration missing;
        missing.setName(u"nothing"_s);
        QVERIFY(missing.draw({10, 10}, 1).pixelColor(5, 5).alpha() == 0);
    }

    void saysWhenThereIsNoSuchIcon() {
        ui::Icon icon;
        icon.setGlyph(u"no-such-icon"_s);
        QTest::ignoreMessage(QtWarningMsg, "There is no icon \"no-such-icon\"");
        QCOMPARE(icon.draw({24, 24}, 1).pixelColor(12, 12).alpha(), 0);
    }

    void aShadowFadesFromTheMiddleToTheEdge() {
        ui::SoftShadow shadow;
        const QImage image = shadow.draw({200, 100}, 1);
        QVERIFY(image.pixelColor(100, 50).alpha() > 250);
        // On the edge of the box itself it is half as dark.
        QVERIFY(qAbs(image.pixelColor(20, 50).alpha() - 133) < 8);
        QVERIFY(image.pixelColor(0, 50).alpha() < 8);
    }

    void everyPictureOfTheMoleIsThere() {
        QList<QImage> seen;
        for (int i = 0; i <= static_cast<int>(Picture::FrozenWireGuardError); ++i) {
            const QImage image = still(static_cast<Picture>(i));
            QCOMPARE(image.size(), mascotSize);
            QVERIFY(!seen.contains(image));
            seen << image;
        }
    }

    void theMoleWipesFromBelow() {
        QQuickWindow window;
        ui::Mascot item(window.contentItem());
        item.setSize(mascotSize);
        window.show();
        item.setEstablished(Picture::Disconnected);
        item.setDestination(Picture::Disconnected);
        item.ensurePolished();
        QCOMPARE(item.progress(), 1.0);
        item.setDestination(Picture::Mullvad);
        item.ensurePolished();
        QVERIFY(item.progress() < 1);
        QTRY_VERIFY(item.progress() > 0.3 && item.progress() < 0.9);
        const QImage image = item.draw(mascotSize, 1);
        const QImage old = still(Picture::Disconnected);
        const QImage next = still(Picture::Mullvad);
        const QRect top(0, 0, mascotSize.width(), mascotSize.height() / 2);
        const QRect bottom(0, mascotSize.height() - 5, mascotSize.width(), 5);
        // Only the lower half changes, and the new picture comes from below.
        QCOMPARE(image.copy(top), old.copy(top));
        QCOMPARE(image.copy(bottom), next.copy(bottom));
        // It starts over, because the connection takes longer.
        const qreal reached = item.progress();
        QTRY_VERIFY_WITH_TIMEOUT(item.progress() < reached, 20000);
        item.setEstablished(Picture::Mullvad);
        QTRY_COMPARE_WITH_TIMEOUT(item.progress(), 1.0, 20000);
        QCOMPARE(item.draw(mascotSize, 1).copy(bottom), next.copy(bottom));
    }

    void theMoleStandsStillWithReducedMotion() {
        QQuickWindow window;
        ui::Mascot item(window.contentItem());
        item.setSize(mascotSize);
        item.setDestination(Picture::Both);
        item.ensurePolished();
        QVERIFY(item.progress() < 1);
        // Also in the middle of a wipe.
        item.setReducedMotion(true);
        QCOMPARE(item.progress(), 1.0);
        QCOMPARE(item.draw(mascotSize, 1), still(Picture::Both));
        // It still connects when things may move again.
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        QCOMPARE(item.progress(), 1.0);
        item.setReducedMotion(false);
        QTRY_VERIFY(item.progress() < 1);
    }

    void theMoleRestsWhileNobodySeesIt_data() {
        QTest::addColumn<bool>("isLater");
        QTest::newRow("parent in the constructor") << false;
        QTest::newRow("parent later, as in QML") << true;
    }

    void theMoleRestsWhileNobodySeesIt() {
        QFETCH(bool, isLater);
        QQuickWindow window;
        ui::Mascot item(isLater ? nullptr : window.contentItem());
        if (isLater)
            item.setParentItem(window.contentItem());
        item.setSize(mascotSize);
        item.setDestination(Picture::Mullvad);
        TimerEvents timer(item);
        const auto rests = [&] {
            timer.count = 0;
            QTest::qWait(100);
            return timer.count == 0;
        };
        const auto moves = [&] {
            timer.count = 0;
            return QTest::qWaitFor([&] { return timer.count > 2; });
        };
        item.ensurePolished();
        QVERIFY(rests());
        window.show();
        QVERIFY(moves());
        window.hide();
        QVERIFY(rests());
        window.show();
        QVERIFY(moves());
        item.setVisible(false);
        QVERIFY(rests());
        item.setVisible(true);
        QVERIFY(moves());
    }
};

QTEST_MAIN(DrawnItemsTest)
#include "tst_drawn-items.moc"
