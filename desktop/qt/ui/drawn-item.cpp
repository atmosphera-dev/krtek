// SPDX-License-Identifier: GPL-3.0-or-later
#include "drawn-item.h"

#include <QQuickWindow>
#include <QSGImageNode>

namespace krtek::ui {

QRectF rectOnScreenPixels(QSize pixels, qreal scale) {
    // Of an item that is half a pixel off, every column goes to the same side.
    constexpr qreal nudge = 0.01;
    return {QPointF(nudge, nudge) / scale, pixels.toSizeF() / scale};
}

DrawnItem::DrawnItem(QQuickItem *parent) : QQuickItem(parent) {
    setFlag(ItemHasContents);
    setSmooth(false);
}

void DrawnItem::redraw() {
    m_isStale = true;
    update();
}

QSGNode *DrawnItem::updatePaintNode(QSGNode *node, UpdatePaintNodeData *) {
    const qreal scale = window()->effectiveDevicePixelRatio();
    const QSize pixels = (size() * scale).toSize();
    if (pixels.isEmpty()) {
        delete node;
        m_isStale = true;
        return nullptr;
    }
    auto *image = static_cast<QSGImageNode *>(node);
    if (!image || m_isStale) {
        if (!image) {
            image = window()->createImageNode();
            image->setOwnsTexture(true);
        }
        image->setTexture(window()->createTextureFromImage(draw(pixels, scale),
                                                           QQuickWindow::TextureHasAlphaChannel));
        m_isStale = false;
    }
    image->setFiltering(smooth() ? QSGTexture::Linear : QSGTexture::Nearest);
    image->setRect(smooth() ? boundingRect() : rectOnScreenPixels(pixels, scale));
    return image;
}

void DrawnItem::geometryChange(const QRectF &geometry, const QRectF &oldGeometry) {
    QQuickItem::geometryChange(geometry, oldGeometry);
    if (geometry.size() != oldGeometry.size())
        redraw();
}

void DrawnItem::itemChange(ItemChange change, const ItemChangeData &data) {
    QQuickItem::itemChange(change, data);
    if (change == ItemDevicePixelRatioHasChanged)
        redraw();
}

} // namespace krtek::ui
