// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QImage>
#include <QQuickItem>

namespace krtek::ui {

// An item that is drawn into an image, once for each pixel of the screen. So it looks the same with and
// without a graphics card.
class DrawnItem : public QQuickItem {
    Q_OBJECT

public:
    explicit DrawnItem(QQuickItem *parent = nullptr);

    // Of the whole item, for a screen with `scale` pixels per unit.
    virtual QImage draw(QSize pixels, qreal scale) const = 0;

protected:
    void redraw();
    QSGNode *updatePaintNode(QSGNode *node, UpdatePaintNodeData *data) override;
    void geometryChange(const QRectF &geometry, const QRectF &oldGeometry) override;
    void itemChange(ItemChange change, const ItemChangeData &data) override;

private:
    bool m_isStale = true;
};

} // namespace krtek::ui
