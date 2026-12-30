// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "account/account-routes.h"
#include "app-for-tests.h"

#include <QMetaEnum>

inline QString nameOf(krtek::Route route) {
    return QString::fromLatin1(QMetaEnum::fromType<krtek::Route>().valueToKey(int(route)));
}

inline QList<krtek::Route> allPages() {
    QList<krtek::Route> routes;
    const auto known = QMetaEnum::fromType<krtek::Route>();
    for (int i = 0; i < known.keyCount(); ++i)
        routes << krtek::Route(known.value(i));
    return routes;
}

// Opens it from the main page. False if there is nothing to see on it in this state, so the app leaves it.
inline bool openPage(AppForTests &app, krtek::Route route) {
    auto &navigation = app.session.navigation;
    // Not always at once, but with the next news about the account.
    if (!app.session.account.isLoggedIn() && krtek::account::isForgottenWithAccount(route))
        return false;
    navigation.reset(krtek::Route::Main);
    if (route != krtek::Route::Main)
        navigation.push(route);
    const auto isStill = [&app] {
        return app.session.navigation.shown().id == app.session.navigation.current().id &&
               app.items(QStringLiteral("Page")).size() == 1;
    };
    // The app can leave it again as soon as it is open.
    QTest::qWait(20);
    if (!QTest::qWaitFor(isStill))
        qFatal("%ls does not open", qUtf16Printable(nameOf(route)));
    if (app.route() != route)
        return false;
    // Its list is read in the background.
    if (route == krtek::Route::SplitTunneling &&
        !QTest::qWaitFor([&app] { return !app.items(QStringLiteral("AppRow")).isEmpty(); }))
        qFatal("The apps are not shown");
    return true;
}

// Instead of what this computer has.
inline krtek::app::Apps::Options oneApp() {
    return {.read = [](const QString &) {
        return QList<krtek::desktop::App>{
            {.path = QStringLiteral("/usr/share/applications/shovel.desktop"),
             .name = QStringLiteral("Shovel")}};
    }};
}
