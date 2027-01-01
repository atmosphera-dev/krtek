// SPDX-License-Identifier: GPL-3.0-or-later
#include "menu-place.h"

#include "list-keys.h"

#include <QQuickWindow>

namespace krtek::ui {

QRectF visibleArea(const QQuickItem &item) {
    QRectF area(QPointF(), item.window() ? QSizeF(item.window()->size()) : QSizeF());
    for (const auto *parent = item.parentItem(); parent; parent = parent->parentItem()) {
        if (parent->inherits("QQuickFlickable"))
            area &= parent->mapRectToScene(parent->boundingRect());
    }
    return area;
}

void MenuPlace::measure(QQuickItem *item, qreal menuHeight, qreal gap, bool prefersAbove) {
    if (!item)
        return;
    const QRectF area = visibleArea(*item);
    const QRectF box = item->mapRectToScene(item->boundingRect());
    const qreal below = area.bottom() - box.bottom();
    const qreal above = box.top() - area.top();
    m_isAbove = prefersAbove
                    ? menuPlacement(menuHeight + 2 * gap, above, below) == MenuPlacement::Below
                    : menuPlacement(menuHeight + 2 * gap, below, above) == MenuPlacement::Above;
    // On neither side: then it is where there is more of it.
    const bool fits = menuHeight + 2 * gap <= (m_isAbove ? above : below);
    if (!fits)
        m_isAbove = above > below;
    m_room = qMax((m_isAbove ? above : below) - 2 * gap, 0.0);
    emit changed();
}

} // namespace krtek::ui
