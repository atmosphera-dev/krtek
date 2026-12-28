// SPDX-License-Identifier: GPL-3.0-or-later
#include "roving-focus.h"

#include "list-keys.h"

#include <algorithm>

#include <QQuickWindow>
#include <QTimerEvent>

namespace krtek::ui {

namespace {

constexpr auto listProperty = "_krtek_rovingFocus";

RovingStop *stopOf(QQuickItem *item) {
    return qobject_cast<RovingStop *>(qmlAttachedPropertiesObject<RovingStop>(item, false));
}

void collect(QQuickItem *parent, QList<QQuickItem *> &rows) {
    for (auto *item : parent->childItems()) {
        if (!item->isVisible() || !item->isEnabled())
            continue;
        if (stopOf(item))
            rows << item;
        else
            collect(item, rows);
    }
}

bool holds(const QQuickItem *row, const QQuickItem *focused) {
    return focused && (row == focused || row->isAncestorOf(focused));
}

} // namespace

RovingStop::RovingStop(QObject *item) : QObject(item), m_item(qobject_cast<QQuickItem *>(item)) {
    if (!m_item)
        return;
    connect(m_item, &QQuickItem::parentChanged, this, &RovingStop::tellList);
    connect(m_item, &QQuickItem::visibleChanged, this, &RovingStop::tellList);
    connect(m_item, &QQuickItem::enabledChanged, this, &RovingStop::tellList);
}

RovingStop::~RovingStop() = default;

void RovingStop::setSelected(bool isSelected) {
    tellList();
    if (m_isSelected == isSelected)
        return;
    m_isSelected = isSelected;
    emit selectedChanged();
}

void RovingStop::tellList() {
    for (auto *item = m_item.data(); item; item = item->parentItem()) {
        if (auto *list = item->property(listProperty).value<RovingFocus *>()) {
            list->updateSoon();
            return;
        }
    }
}

void RovingFocus::setContainer(QQuickItem *container) {
    if (m_container == container)
        return;
    if (m_container) {
        m_container->setProperty(listProperty, {});
        m_container->disconnect(this);
    }
    m_container = container;
    if (container) {
        container->setProperty(listProperty, QVariant::fromValue(this));
        connect(container, &QQuickItem::windowChanged, this, &RovingFocus::watchWindow);
        connect(container, &QQuickItem::childrenChanged, this, &RovingFocus::updateSoon);
        watchWindow(container->window());
    }
    updateSoon();
    emit containerChanged();
}

bool RovingFocus::press(int key) {
    const auto rows = this->rows();
    if (rows.isEmpty() || !m_container->window())
        return false;
    const auto *focused = m_container->window()->activeFocusItem();
    int current = -1;
    for (int i = 0; i < rows.size(); ++i) {
        if (holds(rows[i], focused))
            current = i;
    }
    const auto next = rowAfterKey(static_cast<Qt::Key>(key), current, static_cast<int>(rows.size()),
                                  m_wraps ? ListEnds::Wrap : ListEnds::Stop);
    if (!next)
        return false;
    if (*next != current) {
        rows[*next]->forceActiveFocus(Qt::TabFocusReason);
        emit moved(rows[*next]);
    }
    return true;
}

void RovingFocus::focusStart() {
    const auto rows = this->rows();
    const auto selected =
        std::ranges::find_if(rows, [](QQuickItem *row) { return stopOf(row)->isSelected(); });
    if (!rows.isEmpty())
        (selected == rows.end() ? rows.first() : *selected)->forceActiveFocus(Qt::TabFocusReason);
}

void RovingFocus::timerEvent(QTimerEvent *event) {
    if (event->timerId() == m_timer.timerId()) {
        m_timer.stop();
        update();
    }
}

QList<QQuickItem *> RovingFocus::rows() const {
    QList<QQuickItem *> rows;
    if (m_container)
        collect(m_container, rows);
    return rows;
}

void RovingFocus::updateSoon() {
    if (!m_timer.isActive())
        m_timer.start(0, this);
}

// While the focus is in the list, Tab leaves it from there.
void RovingFocus::update() {
    const auto rows = this->rows();
    if (rows.isEmpty())
        return;
    const auto *focused =
        m_container->window() ? m_container->window()->activeFocusItem() : nullptr;
    QQuickItem *start = rows.first();
    for (auto *row : rows) {
        if (stopOf(row)->isSelected())
            start = row;
    }
    for (auto *row : rows) {
        if (holds(row, focused))
            start = row;
    }
    for (auto *row : rows)
        row->setActiveFocusOnTab(m_tabsThrough || row == start);
}

void RovingFocus::watchWindow(QQuickWindow *window) {
    if (window)
        connect(window, &QQuickWindow::activeFocusItemChanged, this, &RovingFocus::update,
                Qt::UniqueConnection);
}

} // namespace krtek::ui
