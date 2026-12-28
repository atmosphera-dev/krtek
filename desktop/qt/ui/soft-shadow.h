// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "drawn-item.h"

namespace krtek::ui {

// How much of a blurred edge from `start` to `end` lies over a point, from 0 to 1.
qreal blurredSpan(qreal point, qreal start, qreal end, qreal blur);

// A black shadow of a rectangle that is `blur` smaller than the item on each side. Like the box-shadow of
// CSS with this blur.
class SoftShadow : public DrawnItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(qreal blur READ blur WRITE setBlur NOTIFY blurChanged FINAL)

public:
    using DrawnItem::DrawnItem;

    qreal blur() const { return m_blur; }
    void setBlur(qreal blur);

    QImage draw(QSize pixels, qreal scale) const override;

signals:
    void blurChanged();

private:
    qreal m_blur = 20;
};

} // namespace krtek::ui
