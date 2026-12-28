// SPDX-License-Identifier: GPL-3.0-or-later
#include "focus-follower.h"

#include "list-keys.h"

#include <QQuickWindow>

namespace krtek::ui {

namespace {

// Enough for the ring around a button.
constexpr qreal space = 8;

} // namespace

void FocusFollower::setView(QQuickItem *view) {
    if (m_view == view)
        return;
    if (m_view)
        m_view->disconnect(this);
    m_view = view;
    if (view)
        connect(view, &QQuickItem::windowChanged, this, &FocusFollower::watch);
    watch(view ? view->window() : nullptr);
    emit viewChanged();
}

void FocusFollower::show(QQuickItem *item) {
    if (!m_view || !item)
        return;
    const qreal scrolled = m_view->property("contentY").toReal();
    const QRectF box = item->mapRectToItem(m_view, item->boundingRect());
    const qreal next = scrolledToShow(scrolled, m_view->height(), scrolled + box.top() - space,
                                      box.height() + 2 * space);
    const qreal last = qMax(m_view->property("contentHeight").toReal() - m_view->height(), 0.0);
    m_view->setProperty("contentY", qBound(0.0, next, last));
}

void FocusFollower::watch(QQuickWindow *window) {
    disconnect(m_connection);
    if (window)
        m_connection = connect(window, &QQuickWindow::activeFocusItemChanged, this,
                               &FocusFollower::onFocusChanged);
}

void FocusFollower::onFocusChanged() {
    auto *item = m_view->window() ? m_view->window()->activeFocusItem() : nullptr;
    // What was clicked is where the user looks already.
    if (!item || !m_view->isAncestorOf(item))
        return;
    const QVariant reason = item->property("focusReason");
    if (!reason.isValid() || reason.toInt() != Qt::MouseFocusReason)
        show(item);
}

} // namespace krtek::ui
