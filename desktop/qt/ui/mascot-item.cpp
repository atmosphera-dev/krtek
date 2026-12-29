// SPDX-License-Identifier: GPL-3.0-or-later
#include "mascot-item.h"

#include <QQuickWindow>
#include <QTimerEvent>

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;

namespace krtek::ui {

using mascot::Picture;

namespace {

// The drawings have empty space above and below the mole.
constexpr qreal heightOfDrawing = 1.28;
constexpr auto step = 16ms;

// The middle of the drawing, as large as the item. The last ones are kept, because a wipe needs two of
// them for each of its steps.
QImage pictureOf(Picture picture, QSize pixels) {
    struct Scaled {
        Picture picture;
        QImage image;
    };
    static QList<Scaled> last;
    for (const auto &scaled : std::as_const(last)) {
        if (scaled.picture == picture && scaled.image.size() == pixels)
            return scaled.image;
    }
    const QImage drawing(":/krtek/mascot/"_L1 + mascot::fileName(picture) + ".webp"_L1);
    if (drawing.isNull())
        qWarning("The picture of the mole can't be read");
    const QImage scaled =
        drawing.scaledToHeight(qRound(pixels.height() * heightOfDrawing), Qt::SmoothTransformation);
    const QPoint corner((scaled.width() - pixels.width()) / 2,
                        (scaled.height() - pixels.height()) / 2);
    const QImage middle =
        scaled.copy(QRect(corner, pixels)).convertedTo(QImage::Format_ARGB32_Premultiplied);
    if (last.size() == 2)
        last.removeFirst();
    last << Scaled{picture, middle};
    return middle;
}

QRgb mixed(QRgb from, QRgb to, int part) {
    const auto mix = [part](int a, int b) { return (a * (256 - part) + b * part) >> 8; };
    return qRgba(mix(qRed(from), qRed(to)), mix(qGreen(from), qGreen(to)),
                 mix(qBlue(from), qBlue(to)), mix(qAlpha(from), qAlpha(to)));
}

} // namespace

// A parent that is given here brings its window without itemChange().
Mascot::Mascot(QQuickItem *parent) : DrawnItem(parent) {
    watchWindow(window());
}

void Mascot::setEstablished(Picture picture) {
    changeState({picture, m_state.destination});
}

void Mascot::setDestination(Picture picture) {
    changeState({m_state.established, picture});
}

void Mascot::changeState(const mascot::State &state) {
    if (m_state == state)
        return;
    m_state = state;
    // Both halves of the state change one after the other. The wipe starts with both.
    polish();
    emit stateChanged();
}

void Mascot::setReducedMotion(bool reducedMotion) {
    if (m_reducedMotion == reducedMotion)
        return;
    m_reducedMotion = reducedMotion;
    // It can be switched on while a wipe is running.
    if (reducedMotion) {
        m_wipe.finish();
        showProgress();
    } else {
        // Something may still be connecting.
        polish();
    }
    emit reducedMotionChanged();
}

void Mascot::componentComplete() {
    m_wipe = mascot::Wipe(m_state.established);
    DrawnItem::componentComplete();
    polish();
}

void Mascot::updatePolish() {
    m_wipe.show(m_state, m_reducedMotion);
    showProgress();
}

void Mascot::timerEvent(QTimerEvent *event) {
    if (event->timerId() != m_timer.timerId()) {
        DrawnItem::timerEvent(event);
        return;
    }
    m_wipe.advance(static_cast<int>(m_sinceLastStep.restart()));
    showProgress();
}

void Mascot::itemChange(ItemChange change, const ItemChangeData &data) {
    DrawnItem::itemChange(change, data);
    if (change == ItemSceneChange)
        watchWindow(data.window);
    if (change == ItemSceneChange || change == ItemVisibleHasChanged)
        runTimer();
}

void Mascot::watchWindow(QQuickWindow *window) {
    disconnect(m_windowVisible);
    if (!window)
        return;
    m_windowVisible = connect(window, &QWindow::visibleChanged, this, &Mascot::runTimer);
    polish();
}

void Mascot::showProgress() {
    runTimer();
    redraw();
    emit progressChanged();
}

// Only while something moves and somebody can see it: the app spends most of its time in the tray.
void Mascot::runTimer() {
    const bool isSeen = isVisible() && window() && window()->isVisible();
    if (m_wipe.isFinished() || !isSeen) {
        m_timer.stop();
    } else if (!m_timer.isActive()) {
        m_sinceLastStep.start();
        m_timer.start(step, Qt::PreciseTimer, this);
    }
}

QImage Mascot::draw(QSize pixels, qreal) const {
    const auto &transition = m_wipe.current();
    if (m_wipe.isFinished())
        return pictureOf(transition.to, pixels);
    const QImage from = pictureOf(transition.from, pixels);
    const QImage to = pictureOf(transition.to, pixels);
    QImage image(pixels, QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < pixels.height(); ++y) {
        const qreal revealed = mascot::revealedAt((y + 0.5) / pixels.height(), m_wipe.progress(),
                                                  transition.direction, transition.band);
        const int part = qRound(revealed * 256);
        const auto *fromLine = reinterpret_cast<const QRgb *>(from.constScanLine(y));
        const auto *toLine = reinterpret_cast<const QRgb *>(to.constScanLine(y));
        auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
        for (int x = 0; x < pixels.width(); ++x)
            line[x] = mixed(fromLine[x], toLine[x], part);
    }
    return image;
}

} // namespace krtek::ui
