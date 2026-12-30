// SPDX-License-Identifier: GPL-3.0-or-later
#include "location-pictures.h"

#include "page-steps.h"

using namespace Qt::StringLiterals;

namespace {

using App = AppForTests;
using Steps = std::function<void(App &)>;

void pressEach(App &app, const QStringList &names) {
    for (const auto &name : names) {
        app.waitFor(name);
        app.click(name);
        QTest::qWait(400);
    }
}

Steps locations(const QStringList &pressed = {}) {
    return [pressed](App &app) {
        openLocations(app);
        QTest::qWait(300);
        pressEach(app, pressed);
    };
}

// Scrolls on as in the pictures of the Electron app: each time by 85 % of what is shown.
Steps part(int number) {
    return [number](App &app) {
        const auto lists = app.items(u"QQuickListView"_s);
        auto *view = lists.isEmpty() ? app.items(u"ScrollArea"_s).last() : lists.first();
        const qreal first = view->property("originY").toReal();
        const qreal end = view->property("contentHeight").toReal() - view->height();
        view->setProperty(
            "contentY", first + qBound(0.0, (number - 1) * 0.85 * view->height(), qMax(end, 0.0)));
        QTest::qWait(100);
    };
}

// Scrolls to the end, and in the small window not all the way, as the browser does for Japan.
void scrollToJapan(App &app) {
    part(9)(app);
    if (app.window.width() < 700) {
        auto *view = app.items(u"QQuickListView"_s).first();
        view->setProperty("contentY", view->property("contentY").toReal() - 12);
    }
}

// Opens a menu with the mouse. It has to do that again after the window has another size.
Steps menu(const QString &button, const QString &option, const Steps &scroll = [](App &) {}) {
    return [button, option, scroll](App &app) {
        if (app.has(option, QAccessible::MenuItem)) {
            app.press(Qt::Key_Escape);
            QTest::qWait(300);
        }
        scroll(app);
        app.click(button);
        QTest::qWait(300);
    };
}

Steps filter(const QStringList &pressed = {}) {
    return locations(QStringList{u"Open select location menu"_s, u"Filters"_s} + pressed);
}

Steps searched(const QString &text) {
    return [text](App &app) {
        openLocations(app);
        QTest::qWait(300);
        app.type(text);
        QTest::qWait(600);
    };
}

// A new list with a name that is there already.
Steps named(const QString &text) {
    return [text](App &app) {
        locations({u"Add a new custom list"_s})(app);
        app.type(text);
        app.press(Qt::Key_Return);
        app.waitFor(u"List names must be unique"_s);
    };
}

// The filter for one way around censorship.
Steps withMethod(const QString &mode) {
    return [mode](App &app) {
        app.service.control(
            u"change_settings"_s,
            {{u"value"_s,
              QJsonObject{
                  {u"relay_settings"_s,
                   QJsonObject{
                       {u"normal"_s, QJsonObject{{u"wireguard_constraints"_s,
                                                  QJsonObject{{u"multihop"_s, u"Never"_s}}}}}}},
                  {u"obfuscation_settings"_s, QJsonObject{{u"selected_obfuscation"_s, mode}}}}}});
        openLocations(app);
        QTest::qWait(300);
    };
}

} // namespace

const QList<PagePicture> &locationPictures() {
    static const QStringList unfolded{u"Expand Sweden"_s, u"Expand Gothenburg"_s};
    static const QStringList otherHop{u"Expand Germany"_s, u"Expand Berlin"_s};
    static const QStringList recentsOff{u"Open select location menu"_s, u"Disable recents"_s,
                                        u"Disable"_s};
    static const QList<PagePicture> all{
        {u"S38_default"_s, u"logged-in"_s, locations(), part(1)},
        {u"S38_default-part2"_s, u"logged-in"_s, locations(), part(2)},
        {u"S38_unfolded"_s, u"logged-in"_s, locations(unfolded), part(1)},
        {u"S38_unfolded-part2"_s, u"logged-in"_s, locations(unfolded), part(2)},
        {u"S38_unfolded-part3"_s, u"logged-in"_s, locations(unfolded), part(3)},
        {u"S38_chosen-server"_s, u"multihop"_s, locations(), part(1)},
        {u"S38_chosen-server-part2"_s, u"multihop"_s, locations(), part(2)},
        {u"S38_chosen-server-part3"_s, u"multihop"_s, locations(), part(3)},
        {u"S38_entry"_s, u"multihop"_s, locations({u"Entry"_s}), part(1)},
        {u"S38_entry-part2"_s, u"multihop"_s, locations({u"Entry"_s}), part(2)},
        {u"S38_entry-part3"_s, u"multihop"_s, locations({u"Entry"_s}), part(3)},
        {u"S38_exit-of-other-hop"_s, u"multihop"_s, locations(otherHop), part(1)},
        {u"S38_exit-of-other-hop-part2"_s, u"multihop"_s, locations(otherHop), part(2)},
        {u"S38_exit-of-other-hop-part3"_s, u"multihop"_s, locations(otherHop), part(3)},
        {u"S38_custom-lists"_s, u"custom-lists"_s, locations({u"Expand Nordic"_s}), part(1)},
        {u"S38_custom-lists-part2"_s, u"custom-lists"_s, locations({u"Expand Nordic"_s}), part(2)},
        {u"S38_recents"_s, u"recents"_s, locations(), part(1)},
        {u"S38_recents-part2"_s, u"recents"_s, locations(), part(2)},
        {u"S38_recents-off"_s, u"logged-in"_s, locations(recentsOff), part(1)},
        {u"S38_filtered"_s, u"filtered"_s, locations(), part(1)},
        {u"S38_filtered-part2"_s, u"filtered"_s, locations(), part(2)},
        {u"S38_only-quic"_s, u"logged-in"_s, withMethod(u"QUIC"_s)},
        {u"S38_only-lwo"_s, u"logged-in"_s, withMethod(u"LWO"_s)},
        {u"S38_search"_s, u"custom-lists"_s, searched(u"got"_s), part(1)},
        {u"S38_search-part2"_s, u"custom-lists"_s, searched(u"got"_s), part(2)},
        {u"S38_search-part3"_s, u"custom-lists"_s, searched(u"got"_s), part(3)},
        {u"S38_search-nothing"_s, u"logged-in"_s, searched(u"nowhere"_s)},
        {u"S38_long-names"_s, u"long-names"_s, locations(), part(1)},
        {u"S38_long-names-part2"_s, u"long-names"_s, locations(), part(2)},
        {u"S38_menu"_s, u"logged-in"_s, locations({u"Open select location menu"_s})},
        {u"S38_menu-multihop"_s, u"multihop"_s, locations({u"Open select location menu"_s})},
        {u"S38_menu-of-place"_s, u"custom-lists"_s, locations(),
         menu(u"Open menu for Germany"_s, u"Add Germany to new list"_s)},
        {u"S38_menu-of-place-multihop"_s, u"multihop"_s, locations(),
         menu(u"Open menu for Japan"_s, u"Add Japan to new list"_s)},
        {u"S38_menu-of-place-entry"_s, u"multihop"_s, locations({u"Entry"_s}),
         menu(u"Open menu for Japan"_s, u"Add Japan to new list"_s, scrollToJapan)},
        {u"S38_menu-of-list"_s, u"custom-lists"_s, locations({u"Open menu for Nordic"_s})},
        {u"S38_menu-in-list"_s, u"custom-lists"_s,
         locations({u"Expand Nordic"_s, u"Open menu for Gothenburg"_s})},
        {u"S38_menu-new-list"_s, u"logged-in"_s,
         locations({u"Open menu for Germany"_s, u"Add Germany to new list"_s})},
        {u"S38_removing-from-list"_s, u"custom-lists"_s,
         [](App &app) {
             locations({u"Expand Nordic"_s})(app);
             app.service.holdNext(u"UpdateCustomList"_s, 5);
             pressEach(app, {u"Open menu for Gothenburg"_s, u"Remove from list"_s});
         }},
        {u"S38_create-list"_s, u"logged-in"_s, locations({u"Add a new custom list"_s})},
        {u"S38_create-list-filled"_s, u"logged-in"_s,
         [](App &app) {
             locations({u"Add a new custom list"_s})(app);
             app.type(u"Meadow"_s);
         }},
        {u"S38_create-list-name-taken"_s, u"custom-lists"_s, named(u"Nordic"_s)},
        {u"S38_edit-list"_s, u"custom-lists"_s,
         locations({u"Open menu for Nordic"_s, u"Edit name"_s})},
        {u"S38_question-delete-list"_s, u"custom-lists"_s,
         locations({u"Open menu for Nordic"_s, u"Delete"_s})},
        {u"S38_question-recents"_s, u"recents"_s,
         locations({u"Open select location menu"_s, u"Disable recents"_s})},
        {u"S39_default"_s, u"logged-in"_s, filter(), part(1)},
        {u"S39_default-part2"_s, u"logged-in"_s, filter(), part(2)},
        {u"S39_default-part3"_s, u"logged-in"_s, filter(), part(3)},
        {u"S39_filtered"_s, u"filtered"_s, filter(), part(1)},
        {u"S39_filtered-part2"_s, u"filtered"_s, filter(), part(2)},
        {u"S39_owned"_s, u"logged-in"_s, filter({u"Mullvad owned only"_s}), part(1)},
        {u"S39_owned-part2"_s, u"logged-in"_s, filter({u"Mullvad owned only"_s}), part(2)},
        {u"S39_nothing-chosen"_s, u"logged-in"_s, filter({u"All providers"_s}), part(1)},
        {u"S39_nothing-chosen-part2"_s, u"logged-in"_s, filter({u"All providers"_s}), part(2)},
        {u"S39_nothing-chosen-part3"_s, u"logged-in"_s, filter({u"All providers"_s}), part(3)},
        {u"S39_folded"_s, u"logged-in"_s, filter({u"Ownership"_s, u"Providers"_s})},
    };
    return all;
}
