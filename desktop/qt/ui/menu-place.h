// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QQuickItem>

namespace krtek::ui {

// The part of the window that an item can be seen in when it scrolls, in the coordinates of the window.
QRectF visibleArea(const QQuickItem &item);

// Where the menu of an item opens: under it, unless it only fits above.
class MenuPlace : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool above READ isAbove NOTIFY changed FINAL)
    // The height that a menu can have there. A higher one has to scroll.
    Q_PROPERTY(qreal room READ room NOTIFY changed FINAL)

public:
    using QObject::QObject;

    bool isAbove() const { return m_isAbove; }
    qreal room() const { return m_room; }

    // `gap` is kept free on both sides of the menu.
    Q_INVOKABLE void measure(QQuickItem *item, qreal menuHeight, qreal gap, bool prefersAbove);

signals:
    void changed();

private:
    bool m_isAbove = false;
    qreal m_room = 10000;
};

} // namespace krtek::ui
