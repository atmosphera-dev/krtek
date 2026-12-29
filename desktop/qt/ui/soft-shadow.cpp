// SPDX-License-Identifier: GPL-3.0-or-later
#include "soft-shadow.h"

#include <cmath>

namespace krtek::ui {

qreal blurredSpan(qreal point, qreal start, qreal end, qreal blur) {
    // CSS blurs with a Gaussian whose deviation is half of the blur.
    const qreal width = blur / 2 * std::sqrt(2.0);
    return (std::erf((point - start) / width) - std::erf((point - end) / width)) / 2;
}

void SoftShadow::setBlur(qreal blur) {
    if (m_blur == blur)
        return;
    m_blur = blur;
    redraw();
    emit blurChanged();
}

QImage SoftShadow::draw(QSize pixels, qreal scale) const {
    const qreal blur = m_blur * scale;
    const auto coverage = [blur](int length) {
        QList<qreal> values(length);
        for (int i = 0; i < length; ++i)
            values[i] = blurredSpan(i + 0.5, blur, length - blur, blur);
        return values;
    };
    const auto columns = coverage(pixels.width());
    const auto rows = coverage(pixels.height());
    QImage image(pixels, QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < pixels.height(); ++y) {
        auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
        for (int x = 0; x < pixels.width(); ++x)
            line[x] = qRgba(0, 0, 0, qRound(255 * columns[x] * rows[y]));
    }
    return image;
}

} // namespace krtek::ui
