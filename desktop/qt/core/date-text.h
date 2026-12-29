// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "catalog.h"

#include <QDateTime>

namespace krtek {

// "Jan 27, 2027, 12:00 PM", in the language of the app and the time zone of the computer.
QString dateText(const QDateTime &moment, const Catalog &catalog);

} // namespace krtek
