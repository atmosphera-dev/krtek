// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "app-for-tests.h"

// A state of a page. The names are those of the pictures of the Electron app.
struct PagePicture {
    QString name;
    QString scene;
    // The way there, as a user goes it, and what the service does meanwhile.
    std::function<void(AppForTests &)> steps;
    // Again for each size of the window, for example to scroll.
    std::function<void(AppForTests &)> atEachSize = [](AppForTests &) {};
    // As in the pictures of the Electron app, which is a release.
    QString version = QStringLiteral("2026.5");
    QString changes = krtek::app::Versions::writtenChanges();
    std::function<void(krtek::PreferenceValues &)> preferences{};
};
