// SPDX-License-Identifier: GPL-3.0-or-later
#include "illustration.h"

#include <QPainter>
#include <QSvgRenderer>

using namespace Qt::StringLiterals;

namespace krtek::ui {
namespace {

// Of the outline that is drawn in the pictures.
constexpr qreal corner = 12;

QString fileOf(const QString &name) {
    return ":/krtek/images/"_L1 + name + "-illustration.svg"_L1;
}

} // namespace

void Illustration::setName(const QString &name) {
    if (m_name == name)
        return;
    m_name = name;
    const QSvgRenderer drawing(fileOf(name));
    if (!drawing.isValid())
        qWarning("There is no picture \"%s\"", qPrintable(name));
    setImplicitSize(drawing.viewBoxF().width(), drawing.viewBoxF().height());
    redraw();
    emit nameChanged();
}

QImage Illustration::draw(QSize pixels, qreal) const {
    QImage image(pixels, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QSvgRenderer drawing(fileOf(m_name));
    if (!drawing.isValid())
        return image;
    const QRectF area({0, 0}, pixels.toSizeF());
    const qreal radius = corner * area.width() / drawing.viewBoxF().width();
    QImage shape(pixels, QImage::Format_ARGB32_Premultiplied);
    shape.fill(Qt::transparent);
    QPainter mask(&shape);
    mask.setRenderHint(QPainter::Antialiasing);
    mask.setBrush(Qt::white);
    mask.setPen(Qt::NoPen);
    mask.drawRoundedRect(area, radius, radius);
    mask.end();
    QPainter painter(&image);
    drawing.render(&painter, area);
    // Qt leaves out the shape that some of the files give for this.
    painter.setCompositionMode(QPainter::CompositionMode_DestinationIn);
    painter.drawImage(0, 0, shape);
    return image;
}

} // namespace krtek::ui
