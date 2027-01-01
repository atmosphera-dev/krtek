// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QImage>
#include <QQuickItem>

namespace krtek::ui {

// The place in an item for a picture of it, so that each of the pixels is one of the screen.
QRectF rectOnScreenPixels(QSize pixels, qreal scale);

// An item that is drawn into an image, once for each pixel of the screen. So it looks the same with and
// without a graphics card. Between two pixels it moves to one of them and stays sharp, unless it is `smooth`,
// for one that turns.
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
