// SPDX-License-Identifier: GPL-3.0-or-later
#include "app-info.h"

namespace krtek {

QString productName() {
    return QStringLiteral("Krtek");
}

QString productVersion() {
    return QStringLiteral(KRTEK_PRODUCT_VERSION);
}

} // namespace krtek
