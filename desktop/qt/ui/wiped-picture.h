// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "mascot.h"

#include <QImage>

namespace krtek::ui {

// One moment of the wipe that leads from one picture of the mole to another. Both have the same size, and
// Format_ARGB32_Premultiplied, as the result.
QImage wipedPicture(const QImage &from, const QImage &to, const mascot::Wipe &wipe);

} // namespace krtek::ui
