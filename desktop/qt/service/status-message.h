// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace krtek::service {

// Qt hands over the message of a failed call as it was sent: "Custom%20list%20not%20found".
QString decodeStatusMessage(const QString &message);

} // namespace krtek::service
