// SPDX-License-Identifier: GPL-3.0-or-later
// Reads the configuration of an import. Its limits apply before anything is decoded. The service
// decides whether it is one for WireGuard.
#pragma once

#include "private-networks/secrets.h"
#include "result.h"

#include <functional>

namespace krtek::networks {

inline constexpr qsizetype maxImportBytes = 64 * 1024;
inline constexpr qsizetype maxPictureBytes = 16 * 1024 * 1024;

using ImportContents = Result<SecretBytes, ImportError>;

// Pasted text.
ImportContents readImportText(const QString &text);

// The contents of the QR code in a PNG or JPEG, or nothing without one.
using ReadQrCode = std::function<std::optional<SecretBytes>(const QByteArray &picture)>;

// A configuration, or a picture of its QR code.
ImportContents readImportFile(const QString &path, const ReadQrCode &readQrCode);

} // namespace krtek::networks
