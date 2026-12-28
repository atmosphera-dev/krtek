// SPDX-License-Identifier: GPL-3.0-or-later
#include "row-place.h"

namespace krtek::ui {

void RowPlace::place(bool isFirst, bool isLast, bool isOutlined) {
    if (m_isFirst == isFirst && m_isLast == isLast && m_isOutlined == isOutlined)
        return;
    m_isFirst = isFirst;
    m_isLast = isLast;
    m_isOutlined = isOutlined;
    emit changed();
}

RowPlaces::RowPlaces(QObject *parent) : QObject(parent) {
    connect(this, &RowPlaces::outlinedChanged, this, &RowPlaces::update);
    connect(this, &RowPlaces::continuedChanged, this, &RowPlaces::update);
}

void RowPlaces::setContainer(QQuickItem *container) {
    if (m_container == container)
        return;
    if (m_container)
        m_container->disconnect(this);
    m_container = container;
    if (container)
        connect(container, &QQuickItem::childrenChanged, this, &RowPlaces::update);
    update();
    emit containerChanged();
}

void RowPlaces::update() {
    if (!m_container)
        return;
    QList<QQuickItem *> rows;
    for (auto *child : m_container->childItems()) {
        connect(child, &QQuickItem::visibleChanged, this, &RowPlaces::update, Qt::UniqueConnection);
        // A Repeater is an item too.
        if (child->isVisible() && !child->inherits("QQuickRepeater"))
            rows << child;
    }
    for (auto *row : std::as_const(rows)) {
        auto *place = qobject_cast<RowPlace *>(qmlAttachedPropertiesObject<RowPlace>(row));
        place->place(row == rows.first() && !m_isContinued, row == rows.last(), m_isOutlined);
    }
}

} // namespace krtek::ui
