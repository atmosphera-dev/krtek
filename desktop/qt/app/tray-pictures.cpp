// SPDX-License-Identifier: GPL-3.0-or-later
#include "tray-pictures.h"

#include "desktop/tray-content.h"
#include "wiped-picture.h"

#include <QPainter>

using namespace Qt::StringLiterals;

namespace krtek::app {
namespace {

QImage read(const QString &file) {
    const QImage image(u":/krtek/tray/"_s + file);
    if (image.isNull())
        qFatal("The icon %ls is missing in the program", qUtf16Printable(file));
    return image;
}

// Where it is on the icons that have it already: in the lower right corner, almost half as large as they.
QImage withDot(const QImage &image) {
    constexpr QPointF middle(0.76, 0.77);
    constexpr qreal radius = 0.215;
    QImage result = image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    QPainter painter(&result);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(QColor(0xff, 0xd5, 0x24));
    painter.drawEllipse(middle * image.width(), radius * image.width(), radius * image.width());
    return result;
}

} // namespace

TrayImages TrayPictures::placeholder() {
    return {toTrayImage(read(u"lock-placeholder.png"_s))};
}

TrayImages TrayPictures::lock(int frame, bool hasDot) {
    return {toTrayImage(read(desktop::lockFile(frame, hasDot)))};
}

const QList<QImage> &TrayPictures::sizesOf(mascot::Picture picture) {
    auto &sizes = m_read[picture];
    if (sizes.isEmpty()) {
        for (const int size : {16, 32, 48, 64})
            sizes << read(u"%1-%2.png"_s.arg(mascot::fileName(picture)).arg(size));
    }
    return sizes;
}

QIcon TrayPictures::icon(mascot::Picture picture) {
    QIcon icon;
    for (const QImage &image : sizesOf(picture))
        icon.addPixmap(QPixmap::fromImage(image));
    return icon;
}

TrayImages TrayPictures::mole(const mascot::Wipe &wipe, bool hasDot) {
    const auto to = sizesOf(wipe.current().to);
    const auto from = wipe.isFinished() ? to : sizesOf(wipe.current().from);
    constexpr auto format = QImage::Format_ARGB32_Premultiplied;
    TrayImages images;
    for (qsizetype i = 0; i < to.size(); ++i) {
        // At rest it is the picture as it was drawn.
        const QImage image = wipe.isFinished()
                                 ? to[i]
                                 : ui::wipedPicture(from[i].convertToFormat(format),
                                                    to[i].convertToFormat(format), wipe);
        images << toTrayImage(hasDot ? withDot(image) : image);
    }
    return images;
}

} // namespace krtek::app
