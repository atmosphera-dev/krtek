// SPDX-License-Identifier: GPL-3.0-or-later
// What QML has to tell apart, as `Locations.Place`.
#pragma once

#include <QObject>

namespace krtek::locations {
Q_NAMESPACE

enum class Hop { Entry, Exit };
Q_ENUM_NS(Hop)

// A row of "Select location".
enum class RowKind { Title, Note, Place, NothingFound };
Q_ENUM_NS(RowKind)

// The menu behind its "...".
enum class RowMenu { NoMenu, PlaceMenu, ListMenu, PlaceInListMenu };
Q_ENUM_NS(RowMenu)

} // namespace krtek::locations
