// SPDX-License-Identifier: GPL-3.0-or-later
#include "focus-follower.h"

#include "list-keys.h"

#include <QQuickWindow>

namespace krtek::ui {

namespace {

// Enough for the ring around a button.
constexpr qreal space = 8;

// Only the caret counts in a text that can be higher than the page.
bool hasLines(const QQuickItem &item) {
    return item.inherits("QQuickTextEdit") && !item.property("readOnly").toBool();
}

// `boundingRect()` of a field is only its text.
QRectF boxToShow(const QQuickItem &item) {
    return hasLines(item) ? item.property("cursorRectangle").toRectF() : QRectF({}, item.size());
}

// A page that has just been made or changed only places its rows for the next frame.
void placeRowsAround(const QQuickItem &item) {
    QList<QQuickItem *> outside;
    for (auto *parent = item.parentItem(); parent; parent = parent->parentItem())
        outside.prepend(parent);
    for (auto *parent : outside)
        parent->ensurePolished();
}

} // namespace

void FocusFollower::setView(QQuickItem *view) {
    if (m_view == view)
        return;
    if (m_view)
        m_view->disconnect(this);
    m_view = view;
    if (view) {
        connect(view, &QQuickItem::windowChanged, this, &FocusFollower::watch);
        // The page grows a moment after the text in it.
        connect(view, SIGNAL(contentHeightChanged()), this, SLOT(followCaret()));
    }
    watch(view ? view->window() : nullptr);
    emit viewChanged();
}

qreal FocusFollower::placeOf(QQuickItem &item) const {
    placeRowsAround(item);
    return m_view->property("contentY").toReal() + item.mapToItem(m_view, QPointF()).y();
}

void FocusFollower::showInMiddle(QQuickItem *item) {
    if (m_view && item)
        scrollTo(placeOf(*item) - (m_view->height() - item->height()) / 2);
}

void FocusFollower::showAtTop(QQuickItem *item) {
    if (m_view && item)
        scrollTo(placeOf(*item) -
                 space); // as `show()`, so that nothing moves when it gets the focus
}

void FocusFollower::show(QQuickItem *item) {
    if (!m_view || !item)
        return;
    placeRowsAround(*item);
    const qreal scrolled = m_view->property("contentY").toReal();
    const QRectF box = item->mapRectToItem(m_view, boxToShow(*item));
    scrollTo(scrolledToShow(scrolled, m_view->height(), scrolled + box.top() - space,
                            box.height() + 2 * space));
}

bool FocusFollower::pageKey(int key, int modifiers) {
    if (!m_view || modifiers || (key != Qt::Key_PageUp && key != Qt::Key_PageDown))
        return false;
    // Leave some of the previous page in view so a line across the edge stays readable.
    const auto step = m_view->height() * 0.9;
    scrollTo(m_view->property("contentY").toReal() + (key == Qt::Key_PageDown ? step : -step));
    return true;
}

void FocusFollower::scrollTo(qreal position) {
    // A long list can start somewhere else than at 0.
    const qreal first = m_view->property("originY").toReal();
    const qreal rest = m_view->property("contentHeight").toReal() - m_view->height();
    m_view->setProperty("contentY", qBound(first, position, first + qMax(rest, 0.0)));
}

void FocusFollower::watch(QQuickWindow *window) {
    disconnect(m_connection);
    if (window)
        m_connection = connect(window, &QQuickWindow::activeFocusItemChanged, this,
                               &FocusFollower::onFocusChanged);
}

QQuickItem *FocusFollower::itemWithFocus() const {
    auto *item = m_view && m_view->window() ? m_view->window()->activeFocusItem() : nullptr;
    return item && m_view->isAncestorOf(item) ? item : nullptr;
}

void FocusFollower::followCaret() {
    if (m_text && m_text == itemWithFocus())
        show(m_text);
}

void FocusFollower::onFocusChanged() {
    if (m_text)
        m_text->disconnect(this);
    auto *item = itemWithFocus();
    m_text = item && hasLines(*item) ? item : nullptr;
    if (m_text)
        connect(m_text, SIGNAL(cursorRectangleChanged()), this, SLOT(followCaret()));
    if (!item)
        return;
    // What was clicked is where the user looks already.
    const QVariant reason = item->property("focusReason");
    if (!reason.isValid() || reason.toInt() != Qt::MouseFocusReason)
        show(item);
}

} // namespace krtek::ui
