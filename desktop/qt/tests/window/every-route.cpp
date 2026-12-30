// SPDX-License-Identifier: GPL-3.0-or-later
#include "every-route.h"

#include "account/account-routes.h"

#include <QMetaEnum>

using namespace Qt::StringLiterals;
using namespace krtek;

namespace {

// What can be read below an item, and what a screen reader is told about it. What was announced is over.
void collectTexts(QQuickItem *item, QStringList &texts) {
    if (!item->isVisible() || QByteArray(item->metaObject()->className()).startsWith("Announcer_"))
        return;
    if (const QString text = item->property("text").toString(); !text.isEmpty())
        texts << text;
    if (auto *interface = QAccessible::queryAccessibleInterface(item)) {
        for (const auto kind : {QAccessible::Name, QAccessible::Description}) {
            if (const QString text = interface->text(kind); !text.isEmpty())
                texts << text;
        }
    }
    for (auto *child : item->childItems())
        collectTexts(child, texts);
}

} // namespace

QString nameOf(Route route) {
    return QString::fromLatin1(QMetaEnum::fromType<Route>().valueToKey(int(route)));
}

QList<Route> allPages() {
    QList<Route> routes;
    const auto known = QMetaEnum::fromType<Route>();
    for (int i = 0; i < known.keyCount(); ++i)
        routes << Route(known.value(i));
    return routes;
}

QStringList textsOf(AppForTests &app) {
    QStringList texts;
    collectTexts(app.window.contentItem(), texts);
    texts.sort();
    return texts;
}

QStringList settledTexts(AppForTests &app) {
    auto texts = textsOf(app);
    for (int same = 0; same < 3; ++same) {
        QTest::qWait(10);
        if (const auto next = textsOf(app); next != texts) {
            texts = next;
            same = 0;
        }
    }
    return texts;
}

bool openPage(AppForTests &app, Route route) {
    auto &navigation = app.session.navigation;
    // Not always at once, but with the next news about the account.
    if (!app.session.account.isLoggedIn() && account::isForgottenWithAccount(route))
        return false;
    // The answer changes texts of several pages.
    if (app.session.account.isLoggedIn() &&
        !QTest::qWaitFor([&app] { return app.session.account.expiry().has_value(); }))
        qFatal("The time of the account is not known");
    navigation.reset(Route::Main);
    if (route != Route::Main)
        navigation.push(route);
    const auto isStill = [&app] {
        return app.session.navigation.shown().id == app.session.navigation.current().id &&
               app.items(u"Page"_s).size() == 1;
    };
    // The app can leave it again as soon as it is open.
    QTest::qWait(20);
    if (!QTest::qWaitFor(isStill))
        qFatal("%ls does not open", qUtf16Printable(nameOf(route)));
    if (app.route() != route)
        return false;
    // Its list is read in the background.
    if (route == Route::SplitTunneling &&
        !QTest::qWaitFor([&app] { return !app.items(u"AppRow"_s).isEmpty(); }))
        qFatal("The apps are not shown");
    // The service is asked for these when the page opens.
    if (route == Route::ManageDevices &&
        !QTest::qWaitFor([&app] { return app.items(u"Spinner"_s).isEmpty(); }))
        qFatal("The devices are not shown");
    return true;
}

app::Apps::Options oneApp() {
    return {.read = [](const QString &) {
        return QList<desktop::App>{
            {.path = u"/usr/share/applications/shovel.desktop"_s, .name = u"Shovel"_s}};
    }};
}
