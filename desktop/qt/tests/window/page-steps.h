// SPDX-License-Identifier: GPL-3.0-or-later
// The ways to the pages of the settings, as a user goes them.
#pragma once

#include "app-for-tests.h"

inline void waitForPage(AppForTests &app, krtek::Route route) {
    QTRY_COMPARE(app.route(), route);
    QTRY_COMPARE(app.items(QStringLiteral("Page")).size(), 1);
}

// Also a row that is below what the window shows.
inline void pressRow(AppForTests &app, const QString &name) {
    app.control(name)->forceActiveFocus(Qt::TabFocusReason);
    app.press(Qt::Key_Space);
}

inline void openSettings(AppForTests &app) {
    app.click(QStringLiteral("Settings"), QAccessible::Button);
    waitForPage(app, krtek::Route::Settings);
}

inline void openRow(AppForTests &app, const QString &name, krtek::Route route) {
    pressRow(app, name);
    waitForPage(app, route);
}

inline void goBack(AppForTests &app, krtek::Route route) {
    app.click(QStringLiteral("Back"));
    waitForPage(app, route);
}

// The row of the main page is named after the place that is chosen.
inline void openLocations(AppForTests &app) {
    for (auto *row : app.items(QStringLiteral("ActionRow"))) {
        const auto *interface = QAccessible::queryAccessibleInterface(row);
        if (interface->text(QAccessible::Name).startsWith(QStringLiteral("Select location."))) {
            app.click(row);
            waitForPage(app, krtek::Route::SelectLocation);
            return;
        }
    }
    qFatal("There is no row for the location");
}

inline QList<QRectF> placesOf(AppForTests &app, const QString &type) {
    QList<QRectF> places;
    for (const auto *item : app.items(type))
        places << item->mapRectToScene(item->boundingRect());
    return places;
}
