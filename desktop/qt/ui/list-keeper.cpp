// SPDX-License-Identifier: GPL-3.0-or-later
#include "list-keeper.h"

#include <QAbstractItemModel>
#include <QQuickWindow>

#include <algorithm>

namespace krtek::ui {
namespace {

std::optional<int> indexOf(const QQuickItem *row) {
    const auto index = row->property("index");
    return index.isValid() && index.toInt() >= 0 ? std::optional(index.toInt()) : std::nullopt;
}

QQuickItem *firstStop(QQuickItem *item) {
    if (!item->isVisible() || !item->isEnabled())
        return nullptr;
    if (item->activeFocusOnTab())
        return item;
    for (auto *child : item->childItems()) {
        if (auto *stop = firstStop(child))
            return stop;
    }
    return nullptr;
}

} // namespace

ListKeeper::ListKeeper(QObject *parent) : QObject(parent) {
    m_sort.setSingleShot(true);
    connect(&m_sort, &QTimer::timeout, this, &ListKeeper::sort);
}

void ListKeeper::setList(QQuickItem *list) {
    if (m_list == list)
        return;
    if (m_list)
        m_list->disconnect(this);
    if (m_content)
        m_content->disconnect(this);
    m_list = list;
    m_content = list ? list->property("contentItem").value<QQuickItem *>() : nullptr;
    if (m_content)
        connect(m_content, &QQuickItem::childrenChanged, &m_sort, qOverload<>(&QTimer::start));
    if (list) {
        connect(list, &QQuickItem::windowChanged, this, &ListKeeper::watchWindow);
        connect(list, SIGNAL(modelChanged()), this, SLOT(watchModel()));
        watchModel();
    }
    watchWindow(list ? list->window() : nullptr);
    emit listChanged();
}

void ListKeeper::layOut() {
    QList<QQuickItem *> outside;
    for (auto *item = m_list ? m_list->parentItem() : nullptr; item; item = item->parentItem())
        outside.prepend(item);
    for (auto *item : outside)
        item->ensurePolished();
    if (m_list)
        QMetaObject::invokeMethod(m_list, "forceLayout");
}

// A row that only gets another place doesn't change the children.
void ListKeeper::watchModel() {
    if (m_model)
        m_model->disconnect(&m_sort);
    m_model = m_list->property("model").value<QObject *>();
    if (auto *model = qobject_cast<QAbstractItemModel *>(m_model))
        connect(model, &QAbstractItemModel::rowsMoved, &m_sort, qOverload<>(&QTimer::start));
}

void ListKeeper::watchWindow(QQuickWindow *window) {
    disconnect(m_windowConnection);
    if (m_window)
        m_window->removeEventFilter(this);
    m_window = window;
    if (window)
        window->installEventFilter(this);
    if (window)
        m_windowConnection = connect(window, &QQuickWindow::activeFocusItemChanged, this,
                                     &ListKeeper::onFocusChanged);
}

void ListKeeper::sort() {
    if (!m_content)
        return;
    QList<std::pair<int, QQuickItem *>> rows;
    for (auto *child : m_content->childItems()) {
        if (const auto index = indexOf(child))
            rows.append({*index, child});
    }
    const auto inOrder = [](const auto &a, const auto &b) { return a.first < b.first; };
    if (std::ranges::is_sorted(rows, inOrder))
        return;
    std::ranges::stable_sort(rows, inOrder);
    for (qsizetype i = 1; i < rows.size(); ++i)
        rows[i].second->stackAfter(rows[i - 1].second);
}

QQuickItem *ListKeeper::rowOf(QQuickItem *item) const {
    while (item && item->parentItem() != m_content)
        item = item->parentItem();
    return item && indexOf(item) ? item : nullptr;
}

QQuickItem *ListKeeper::rowAt(int index) const {
    QQuickItem *row = nullptr;
    QMetaObject::invokeMethod(m_list, "itemAtIndex", qReturnArg(row), index);
    return row;
}

void ListKeeper::showRow(int index) {
    constexpr int contain = 4; // ListView.Contain
    QMetaObject::invokeMethod(m_list, "positionViewAtIndex", index, contain);
    layOut();
}

bool ListKeeper::hasNextStop(QQuickItem *item, int step) const {
    auto *next = item->nextItemInFocusChain(step > 0);
    const auto *row = next && next != item ? rowOf(next) : nullptr;
    // After the last item of the window comes the first one again.
    return row && (*indexOf(row) - *indexOf(rowOf(item))) * step >= 0;
}

void ListKeeper::makeNextStop(int index, int step) {
    const int count = m_list->property("count").toInt();
    for (int next = index + step; next >= 0 && next < count; next += step) {
        if (!rowAt(next))
            showRow(next);
        if (auto *row = rowAt(next); row && firstStop(row))
            return;
    }
    showRow(index);
}

bool ListKeeper::eventFilter(QObject *window, QEvent *event) {
    if (event->type() == QEvent::KeyPress && m_window && m_list) {
        const int key = static_cast<QKeyEvent *>(event)->key();
        auto *item = m_window->activeFocusItem();
        const auto *row = item ? rowOf(item) : nullptr;
        if (row && (key == Qt::Key_Tab || key == Qt::Key_Backtab)) {
            const int index = *indexOf(row);
            const int step = key == Qt::Key_Tab ? 1 : -1;
            showRow(index);
            sort();
            if (!hasNextStop(item, step)) {
                makeNextStop(index, step);
                sort();
            }
        }
    }
    return QObject::eventFilter(window, event);
}

void ListKeeper::onFocusChanged() {
    auto *item = m_window ? m_window->activeFocusItem() : nullptr;
    if (auto *row = item ? rowOf(item) : nullptr; row && row != item) {
        m_isInRow = true;
        const auto reason = item->property("focusReason");
        m_reason = reason.isValid() ? Qt::FocusReason(reason.toInt()) : Qt::OtherFocusReason;
        m_list->setProperty("currentIndex", *indexOf(row));
        return;
    }
    // Its row is gone. The list has the focus instead, or the next row, where nothing may be able to take it.
    if (std::exchange(m_isInRow, false) && hasLostFocus())
        QMetaObject::invokeMethod(this, &ListKeeper::focusNearestRow, Qt::QueuedConnection);
}

bool ListKeeper::hasLostFocus() const {
    auto *item = m_window ? m_window->activeFocusItem() : nullptr;
    return m_list && item && (item == m_list || item == rowOf(item));
}

void ListKeeper::focusNearestRow() {
    if (!hasLostFocus())
        return;
    layOut();
    const int count = m_list->property("count").toInt();
    const int start = qBound(0, m_list->property("currentIndex").toInt(), count);
    const auto take = [this](int index) {
        auto *row = rowAt(index);
        auto *stop = row ? firstStop(row) : nullptr;
        if (stop)
            stop->forceActiveFocus(m_reason);
        return stop != nullptr;
    };
    for (int index = start; index < count; ++index) {
        if (take(index))
            return;
    }
    for (int index = start - 1; index >= 0; --index) {
        if (take(index))
            return;
    }
}

} // namespace krtek::ui
