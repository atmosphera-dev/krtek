// SPDX-License-Identifier: GPL-3.0-or-later
#include "icon.h"

#include <QPainter>
#include <QSvgRenderer>

using namespace Qt::StringLiterals;

namespace krtek::ui {

Icon::Icon(QQuickItem *parent) : DrawnItem(parent) {
    setIconSize(24);
}

void Icon::setGlyph(const QString &glyph) {
    if (m_glyph == glyph)
        return;
    m_glyph = glyph;
    redraw();
    emit glyphChanged();
}

void Icon::setIconSize(qreal size) {
    if (iconSize() == size)
        return;
    setImplicitSize(size, size);
    emit iconSizeChanged();
}

void Icon::setColor(const QColor &color) {
    if (m_color == color)
        return;
    m_color = color;
    redraw();
    emit colorChanged();
}

QImage Icon::draw(QSize pixels, qreal) const {
    QImage image(pixels, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    const auto folder = m_glyph == "spinner"_L1          ? "images/"_L1
                        : m_glyph.startsWith("icon-"_L1) ? "icons/"_L1
                                                         : "icons/material/"_L1;
    QSvgRenderer drawing(":/krtek/"_L1 + folder + m_glyph + ".svg"_L1);
    if (!drawing.isValid()) {
        qWarning("There is no icon \"%s\"", qPrintable(m_glyph));
        return image;
    }
    drawing.setAspectRatioMode(Qt::KeepAspectRatio);
    QPainter painter(&image);
    drawing.render(&painter);
    painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
    painter.fillRect(image.rect(), m_color);
    return image;
}

} // namespace krtek::ui
