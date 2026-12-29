// SPDX-License-Identifier: GPL-3.0-or-later
#include "icon.h"

#include <QFile>
#include <QPainter>
#include <QSvgRenderer>

using namespace Qt::StringLiterals;

namespace krtek::ui {
namespace {

// Many icons have a mask over all of them that counts by its opacity, which lets everything through. Qt
// goes by its color instead, and a grey one would make the icon dimmer.
QByteArray withWhiteMasks(QByteArray svg) {
    return svg.replace("fill=\"#D9D9D9\"", "fill=\"white\"");
}

QByteArray readIcon(const QString &path) {
    QFile file(path);
    return file.open(QFile::ReadOnly) ? withWhiteMasks(file.readAll()) : QByteArray();
}

} // namespace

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
    const bool hasOwnColors =
        m_glyph == "positive"_L1 || m_glyph == "negative"_L1 || m_glyph == "icon-language"_L1;
    const auto folder = hasOwnColors || m_glyph == "spinner"_L1 ? "images/"_L1
                        : m_glyph.startsWith("icon-"_L1)        ? "icons/"_L1
                                                                : "icons/material/"_L1;
    QSvgRenderer drawing(readIcon(":/krtek/"_L1 + folder + m_glyph + ".svg"_L1));
    if (!drawing.isValid()) {
        qWarning("There is no icon \"%s\"", qPrintable(m_glyph));
        return image;
    }
    drawing.setAspectRatioMode(Qt::KeepAspectRatio);
    QPainter painter(&image);
    drawing.render(&painter);
    if (hasOwnColors)
        return image;
    painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
    painter.fillRect(image.rect(), m_color);
    return image;
}

} // namespace krtek::ui
