// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QQuickItem>
#include <QRectF>

namespace krtek::ui {

// What gets darker while the user is shown one place of a page: all rows but that one. Options under a title,
// rows that unfold and texts of their own stay as they are. They say so with `litFrom`, the height in them from
// which on that is.
class DarkPlaces : public QObject {
    Q_OBJECT
    QML_ELEMENT

public:
    using QObject::QObject;

    // In the coordinates of `content`, as wide as it is.
    Q_INVOKABLE QList<QRectF> beside(QQuickItem *content, QQuickItem *shown) const;
};

} // namespace krtek::ui
