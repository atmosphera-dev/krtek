// SPDX-License-Identifier: GPL-3.0-or-later
#include "wiped-picture.h"

namespace krtek::ui {
namespace {

QRgb mixed(QRgb from, QRgb to, int part) {
    const auto mix = [part](int a, int b) { return (a * (256 - part) + b * part) >> 8; };
    return qRgba(mix(qRed(from), qRed(to)), mix(qGreen(from), qGreen(to)),
                 mix(qBlue(from), qBlue(to)), mix(qAlpha(from), qAlpha(to)));
}

} // namespace

QImage wipedPicture(const QImage &from, const QImage &to, const mascot::Wipe &wipe) {
    QImage image(from.size(), QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < image.height(); ++y) {
        const qreal revealed = mascot::revealedAt((y + 0.5) / image.height(), wipe.progress(),
                                                  wipe.current().direction, wipe.current().band);
        const int part = qRound(revealed * 256);
        const auto *fromLine = reinterpret_cast<const QRgb *>(from.constScanLine(y));
        const auto *toLine = reinterpret_cast<const QRgb *>(to.constScanLine(y));
        auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
        for (int x = 0; x < image.width(); ++x)
            line[x] = mixed(fromLine[x], toLine[x], part);
    }
    return image;
}

} // namespace krtek::ui
