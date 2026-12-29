// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "session.h"

namespace krtek::app {

// How a page is made: its file in Krtek.App, and the controller that the file requires as `controller`.
// Both live as long as the page is open.
struct PageKind {
    QString file;
    std::function<std::unique_ptr<QObject>(Session &, const PageEntry &)> makeController;
};

PageKind pageKind(Route route);

} // namespace krtek::app
