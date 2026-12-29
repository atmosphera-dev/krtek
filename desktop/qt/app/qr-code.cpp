// SPDX-License-Identifier: GPL-3.0-or-later
#include "qr-code.h"

#include <QBuffer>
#include <QImageReader>
#include <QPainter>

#include <ZXing/ReadBarcode.h>

#include <cstring>

namespace krtek::app {
namespace {

// Enough detail for a photo of a screen, and small enough to search quickly.
constexpr int longestSide = 1600;

// In shades of gray on white, because a transparent background would otherwise be black.
QImage readPicture(const QByteArray &picture) {
    QBuffer buffer;
    buffer.setData(picture);
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer, picture.startsWith("\x89PNG") ? "png" : "jpeg");
    reader.setAutoDetectImageFormat(false);
    const QSize size = reader.size();
    if (qMax(size.width(), size.height()) > longestSide)
        reader.setScaledSize(
            size.scaled(longestSide, longestSide, Qt::KeepAspectRatio).expandedTo(QSize(1, 1)));
    const QImage image = reader.read();
    if (image.isNull())
        return {};
    QImage gray(image.size(), QImage::Format_Grayscale8);
    gray.fill(Qt::white);
    QPainter(&gray).drawImage(0, 0, image);
    return gray;
}

} // namespace

std::optional<networks::SecretBytes> readQrCode(const QByteArray &picture) {
    QImage image = readPicture(picture);
    if (image.isNull())
        return {};
    const ZXing::ImageView view(image.constBits(), image.width(), image.height(),
                                ZXing::ImageFormat::Lum, int(image.bytesPerLine()));
    const auto code =
        ZXing::ReadBarcode(view, ZXing::ReaderOptions().setFormats(ZXing::BarcodeFormat::QRCode));
    explicit_bzero(image.bits(), size_t(image.sizeInBytes()));
    if (!code.isValid())
        return {};
    const auto &bytes = code.bytes();
    return networks::SecretBytes(QByteArrayView(bytes.data(), qsizetype(bytes.size())));
}

} // namespace krtek::app
