// SPDX-License-Identifier: GPL-3.0-or-later
#include "status-message.h"

namespace krtek::service {

QString decodeStatusMessage(const QString &message) {
    return QString::fromUtf8(QByteArray::fromPercentEncoding(message.toUtf8()));
}

} // namespace krtek::service
