// SPDX-License-Identifier: GPL-3.0-or-later
#include "window-size.h"

namespace krtek {

QSize fitWindowSize(QSize size, QSize available) {
    return size.boundedTo(available).expandedTo(smallestWindowSize);
}

QRect fitWindowBounds(const QRect &bounds, const QRect &screen) {
    const QSize size = fitWindowSize(bounds.size(), screen.size());
    const int maxX = screen.x() + screen.width() - size.width();
    const int maxY = screen.y() + screen.height() - size.height();
    return {
        QPoint(qMax(qMin(bounds.x(), maxX), screen.x()), qMax(qMin(bounds.y(), maxY), screen.y())),
        size};
}

QRect windowInTheMiddle(QSize size, const QRect &screen) {
    QRect window({}, size);
    window.moveCenter(screen.center());
    return window;
}

WindowReaction reactionToWindowChange(bool isShown, bool isSettling) {
    if (!isShown)
        return WindowReaction::Ignore;
    return isSettling ? WindowReaction::Restore : WindowReaction::Save;
}

} // namespace krtek
