// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "private-networks/secrets.h"

#include <optional>

namespace krtek::app {

// The bytes in the QR code of a PNG or JPEG, or nothing without one.
std::optional<networks::SecretBytes> readQrCode(const QByteArray &picture);

} // namespace krtek::app
